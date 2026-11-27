use std::sync::Arc;

use anyhow::Context;
use chrono::Utc;
use feed_rs::model::Link;
use futures_util::future::join_all;
use serde::Deserialize;
use tracing::{info, warn};
use url::Url;

use crate::App;
use crate::config::{Feed, MANUAL_SOURCE};
use crate::extract::{fetch_and_extract, normalize_url};
use crate::workspace::Doc;

/// Fetches every feed once, stores unseen articles, tells Hacker News ads from stories
/// and extracts the new bodies. A failing feed is logged and does not stop the others.
pub async fn collect_once(app: &Arc<App>) {
    let mut new = Vec::new();
    for feed in &app.config.feeds {
        match collect_feed(app, feed).await {
            Ok(mut ids) => {
                info!(feed = %feed.name, new = ids.len(), "collected feed");
                new.append(&mut ids);
            }
            Err(e) => warn!(feed = %feed.name, error = format!("{e:#}"), "failed to collect feed"),
        }
    }
    if let Err(e) = check_hn_items(app).await {
        warn!(error = format!("{e:#}"), "failed to check Hacker News items");
    }
    extract_all(app, new).await;
}

/// The article itself; feeds also list links to comment pages, which come first in some feeds.
fn article_link(links: &[Link]) -> Option<&Link> {
    links.iter().find(|link| link.target.is_none())
}

/// The Hacker News item id in an item's links: its comments page, or the article itself for text posts.
fn hn_item_id(links: &[Link]) -> Option<i64> {
    links.iter().find_map(|link| {
        let url = Url::parse(&link.href).ok()?;
        if url.host_str() != Some("news.ycombinator.com") || url.path() != "/item" {
            return None;
        }
        url.query_pairs().find(|(key, _)| key == "id")?.1.parse().ok()
    })
}

#[derive(Deserialize)]
struct HnItem {
    #[serde(rename = "type")]
    kind: String,
}

/// Looks up the type of every Hacker News item not checked yet; a job post is an ad.
/// An item that cannot be looked up stays unchecked and is tried again on the next collection.
async fn check_hn_items(app: &App) -> anyhow::Result<()> {
    for (id, hn_id) in app.db.unchecked_hn_items()? {
        let url = format!("{}/item/{hn_id}.json", app.config.hacker_news_api);
        let item = async { anyhow::Ok(app.http.get(&url).send().await?.error_for_status()?.json::<HnItem>().await?) };
        match item.await {
            Ok(item) => app.db.set_ad(id, item.kind == "job")?,
            Err(e) => warn!(hn_id, error = format!("{e:#}"), "failed to look up a Hacker News item"),
        }
    }
    Ok(())
}

/// Stores the feed's unseen entries and records the feed as a source of every entry, seen or not.
async fn collect_feed(app: &App, feed: &Feed) -> anyhow::Result<Vec<(i64, String)>> {
    let bytes = app.http.get(&feed.url).send().await?.error_for_status()?.bytes().await?;
    let parsed = feed_rs::parser::parse(&bytes[..]).context("parsing feed")?;
    let mut new = Vec::new();
    // Feeds list the most important entry first; inserting in reverse gives it the highest id,
    // so it is shown first in the newest-first list.
    for entry in parsed.entries.into_iter().rev() {
        let Some(link) = article_link(&entry.links) else { continue };
        let url = match normalize_url(&link.href) {
            Ok(url) => url,
            Err(e) => {
                warn!(error = format!("{e:#}"), "skipping feed entry");
                continue;
            }
        };
        let title = entry
            .title
            .map(|t| t.content.trim().to_owned())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| url.clone());
        let id = match app.db.insert_article(&url, &title, Utc::now())? {
            Some(id) => {
                new.push((id, url));
                id
            }
            None => app.db.find_by_url(&url)?.context("article vanished after conflict")?,
        };
        app.db.add_source(id, &feed.name)?;
        if let Some(hn_id) = hn_item_id(&entry.links) {
            app.db.set_hn_id(id, hn_id)?;
        }
    }
    Ok(new)
}

/// Re-runs extractions that were interrupted (e.g. by a restart).
pub async fn resume_pending(app: &Arc<App>) -> anyhow::Result<()> {
    let pending = app.db.pending_extractions()?;
    extract_all(app, pending).await;
    Ok(())
}

async fn extract_all(app: &Arc<App>, articles: Vec<(i64, String)>) {
    join_all(articles.into_iter().map(|(id, url)| async move {
        let _slot = app.extract_slots.acquire().await.expect("semaphore closed");
        if let Err(e) = extract_article(app, id, &url, false).await {
            warn!(id, error = format!("{e:#}"), "failed to store extraction result");
        }
    }))
    .await;
}

/// Adds an article by URL and extracts it before returning.
/// Returns the id and whether the article is new.
pub async fn add_url(app: &Arc<App>, url: &str) -> anyhow::Result<(i64, bool)> {
    let (id, new) = match app.db.insert_article(url, url, Utc::now())? {
        Some(id) => (id, true),
        None => (app.db.find_by_url(url)?.context("article vanished after conflict")?, false),
    };
    app.db.add_source(id, MANUAL_SOURCE)?;
    if new {
        extract_article(app, id, url, true).await?;
    }
    Ok((id, new))
}

#[cfg(test)]
mod tests {
    use feed_rs::model::{Link, LinkTarget};

    use super::{article_link, hn_item_id};

    fn link(href: &str, target: Option<LinkTarget>) -> Link {
        Link { href: href.to_owned(), target, rel: None, media_type: None, href_lang: None, title: None, length: None }
    }

    #[test]
    fn finds_the_hacker_news_item_of_an_entry() {
        let story = [
            link("https://example.com/post", None),
            link("https://news.ycombinator.com/item?id=101", Some(LinkTarget::Comments)),
        ];
        assert_eq!(hn_item_id(&story), Some(101));
        let text_post = [link("https://news.ycombinator.com/item?id=103", None)];
        assert_eq!(hn_item_id(&text_post), Some(103));
        let elsewhere = [
            link("https://example.com/post", None),
            link("https://example.com/post#comments", Some(LinkTarget::Comments)),
        ];
        assert_eq!(hn_item_id(&elsewhere), None);
        assert_eq!(hn_item_id(&[link("https://news.ycombinator.com/news", None)]), None);
    }

    #[test]
    fn takes_the_article_rather_than_its_comments() {
        let comments_first = [
            link("https://news.ycombinator.com/item?id=104", Some(LinkTarget::Comments)),
            link("https://example.com/first", None),
        ];
        assert_eq!(article_link(&comments_first).unwrap().href, "https://example.com/first");
        assert!(article_link(&comments_first[..1]).is_none());
    }
}

/// A failed fetch or extraction is recorded on the article; only storage errors are returned.
async fn extract_article(app: &App, id: i64, url: &str, use_page_title: bool) -> anyhow::Result<()> {
    match fetch_and_extract(&app.http, url).await {
        Ok(extracted) => {
            if use_page_title && !extracted.title.is_empty() {
                app.db.set_title(id, &extracted.title)?;
            }
            let article = app.db.get_article(id)?.context("article not found")?;
            app.workspace.write(id, Doc::Original, &extracted.markdown)?;
            app.workspace.write_context(id, &article.title, &article.url)?;
            app.db.finish_extraction(id, None)
        }
        Err(e) => app.db.finish_extraction(id, Some(&format!("{e:#}"))),
    }
}
