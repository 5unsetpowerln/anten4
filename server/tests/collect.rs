mod common;

use anten4::collect::{add_url, collect_once};
use anten4::db::ExtractState;
use anten4::workspace::Doc;
use common::{ARTICLE_SENTENCE, NAV_TEXT};

#[tokio::test]
async fn collects_feeds_into_one_deduplicated_list() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{base}/rss.xml"), format!("{base}/atom.xml")], "claude".into());

    collect_once(&app).await;

    let articles = common::all_articles(&app);
    let urls: Vec<_> = articles.iter().map(|a| a.url.as_str()).collect();
    assert_eq!(
        urls,
        [format!("{base}/articles/missing"), format!("{base}/articles/a1"), format!("{base}/articles/a2")],
        "newest first, a1 stored once without fragment and utm parameters"
    );
    let a1 = &articles[1];
    assert_eq!(a1.title, "Article One");

    collect_once(&app).await;
    assert_eq!(common::all_articles(&app).len(), 3, "a second pass adds nothing");
}

#[tokio::test]
async fn records_every_feed_an_article_was_found_in() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{base}/rss.xml"), format!("{base}/atom.xml")], "claude".into());

    collect_once(&app).await;
    collect_once(&app).await;

    let id = |name: &str| app.db.find_by_url(&format!("{base}/articles/{name}")).unwrap().unwrap();
    let sources = app.db.sources(&[id("a1"), id("a2"), id("missing")]).unwrap();
    assert_eq!(sources[&id("a1")], ["feed0", "feed1"], "in the order found, without repeats");
    assert_eq!(sources[&id("a2")], ["feed0"]);
    assert_eq!(sources[&id("missing")], ["feed1"]);

    // Adding a collected article by URL also records the manual source.
    assert_eq!(add_url(&app, &format!("{base}/articles/a2")).await.unwrap(), (id("a2"), false));
    assert_eq!(app.db.sources(&[id("a2")]).unwrap()[&id("a2")], ["feed0", "Manual"]);
}

#[tokio::test]
async fn marks_hacker_news_job_posts_as_ads() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let mut config = common::config(dir.path(), vec![format!("{base}/hn.xml"), format!("{base}/rss.xml")], "claude".into());
    config.hacker_news_api = format!("{base}/hn/v0");
    let app = anten4::App::new(config).unwrap();

    collect_once(&app).await;

    let article = |name: &str| {
        let id = app.db.find_by_url(&format!("{base}/articles/{name}")).unwrap().unwrap();
        app.db.get_article(id).unwrap().unwrap()
    };
    assert_eq!((article("story").hn_id, article("story").ad), (Some(101), Some(false)));
    assert_eq!((article("job").hn_id, article("job").ad), (Some(102), Some(true)));
    // The comments page listed first is neither taken as the article nor missed as the item.
    assert_eq!((article("comments-first").hn_id, article("comments-first").ad), (Some(104), Some(false)));
    assert_eq!(article("a1").ad, None, "articles from other feeds are not checked");
    assert_eq!(article("flaky").ad, None, "a failed lookup is not taken as an answer");

    collect_once(&app).await;
    assert_eq!(article("flaky").ad, Some(false), "and is tried again on the next collection");
    assert_eq!(common::all_articles(&app).len(), 6);
}

#[tokio::test]
async fn extracts_article_body_as_markdown() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{base}/rss.xml")], "claude".into());

    collect_once(&app).await;

    let id = app.db.find_by_url(&format!("{base}/articles/a1")).unwrap().unwrap();
    let article = app.db.get_article(id).unwrap().unwrap();
    assert_eq!(article.extract_state, ExtractState::Ready);
    let original = app.workspace.read(id, Doc::Original).unwrap().unwrap();
    assert!(original.contains(ARTICLE_SENTENCE), "{original}");
    assert!(original.contains("First point about consensus"), "{original}");
    assert!(!original.contains(NAV_TEXT), "navigation must be dropped: {original}");

    let context = std::fs::read_to_string(app.workspace.dir(id).join("CLAUDE.md")).unwrap();
    assert!(context.contains("Article One"));
    assert!(context.contains(&format!("{base}/articles/a1")));
}

#[tokio::test]
async fn records_why_an_article_could_not_be_fetched() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{base}/atom.xml")], "claude".into());

    collect_once(&app).await;

    let id = app.db.find_by_url(&format!("{base}/articles/missing")).unwrap().unwrap();
    let article = app.db.get_article(id).unwrap().unwrap();
    assert_eq!(article.extract_state, ExtractState::Failed);
    assert!(article.extract_error.unwrap().contains("404"));
    assert_eq!(app.workspace.read(id, Doc::Original).unwrap(), None);
}

#[tokio::test]
async fn adds_an_article_by_url_once() {
    let base = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], "claude".into());
    let url = format!("{base}/articles/a3");

    let (id, new) = add_url(&app, &url).await.unwrap();
    assert!(new);
    let article = app.db.get_article(id).unwrap().unwrap();
    assert_eq!(article.extract_state, ExtractState::Ready);
    assert!(article.title.contains("Story a3"), "title comes from the page: {}", article.title);
    assert_eq!(app.db.sources(&[id]).unwrap()[&id], ["Manual"]);

    assert_eq!(add_url(&app, &url).await.unwrap(), (id, false));
}
