use std::sync::Arc;

use anyhow::Context;
use chrono::Utc;
use futures_util::future::join_all;
use tracing::{info, warn};

use crate::App;
use crate::config::{Feed, MANUAL_SOURCE};
use crate::extract::{fetch_and_extract, normalize_url};
use crate::workspace::Doc;

/// Fetches every feed once, stores unseen articles and extracts their bodies.
/// A failing feed is logged and does not stop the others.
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
    extract_all(app, new).await;
}

/// Stores the feed's unseen entries and records the feed as a source of every entry, seen or not.
async fn collect_feed(app: &App, feed: &Feed) -> anyhow::Result<Vec<(i64, String)>> {
    let bytes = app.http.get(&feed.url).send().await?.error_for_status()?.bytes().await?;
    let parsed = feed_rs::parser::parse(&bytes[..]).context("parsing feed")?;
    let mut new = Vec::new();
    // Feeds list the most important entry first; inserting in reverse gives it the highest id,
    // so it is shown first in the newest-first list.
    for entry in parsed.entries.into_iter().rev() {
        let Some(link) = entry.links.first() else { continue };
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
