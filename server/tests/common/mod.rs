#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anten4::App;
use anten4::config::{ClaudeConfig, Config, Feed};
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use tempfile::TempDir;

pub async fn serve(router: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    addr
}

/// A scratch directory inside the cargo target directory.
pub fn scratch_dir() -> TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

pub fn config(data_dir: &Path, feeds: Vec<String>, claude_bin: PathBuf) -> Config {
    Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        data_dir: data_dir.to_owned(),
        static_dir: data_dir.join("static"),
        poll_interval_minutes: 60,
        // Nothing listens here; tests that look up Hacker News items point this at `mock_site`.
        hacker_news_api: "http://127.0.0.1:9/hn/v0".into(),
        claude: ClaudeConfig {
            bin: claude_bin,
            generation_model: "haiku".into(),
            chat_model: None,
            max_concurrent_generations: 2,
            timeout_minutes: 5,
            yomiyasu_skill_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-yomiyasu"),
        },
        feeds: feeds
            .into_iter()
            .enumerate()
            .map(|(i, url)| Feed { name: format!("feed{i}"), url, color: FEED_COLORS[i].into() })
            .collect(),
    }
}

/// The color of feed `i` in `config`.
pub const FEED_COLORS: [&str; 3] = ["#ff6600", "#3366cc", "#22aa55"];

pub fn app(data_dir: &Path, feeds: Vec<String>, claude_bin: PathBuf) -> Arc<App> {
    App::new(config(data_dir, feeds, claude_bin)).unwrap()
}

pub const ARTICLE_SENTENCE: &str = "The quick brown fox studied distributed consensus for three long winters.";
pub const NAV_TEXT: &str = "Subscribe to our newsletter for daily deals";

pub fn article_html(title: &str) -> String {
    let paragraph = format!(
        "{ARTICLE_SENTENCE} It wrote careful notes about leader election, log replication and the many \
         ways that clocks drift apart when nobody is watching them closely enough."
    );
    format!(
        "<!doctype html><html><head><title>{title} | Example Site</title></head><body>\
         <nav><a href=\"/\">Home</a> <a href=\"/about\">About</a> <p>{NAV_TEXT}</p></nav>\
         <article><h1>{title}</h1>\
         <p>{paragraph}</p><p>{paragraph}</p><p>{paragraph}</p><p>{paragraph}</p>\
         <h2>Details</h2><ul><li>First point about consensus</li><li>Second point about clocks</li></ul>\
         <p>{paragraph}</p></article>\
         <footer>Copyright Example Site</footer></body></html>"
    )
}

#[derive(Clone)]
struct Mock {
    base: String,
    /// Whether the Hacker News API already failed once for the flaky item.
    flaky_failed: Arc<AtomicBool>,
}

/// Serves `/rss.xml`, `/atom.xml` and article pages under `/articles/<name>`.
/// `/articles/a1` appears in both feeds; `/articles/missing` returns 404.
/// `/hn.xml` is a Hacker News feed whose items `/hn/v0/item/<id>.json` describes (see `hn_item`).
pub async fn mock_site() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route("/rss.xml", get(rss))
        .route("/atom.xml", get(atom))
        .route("/hn.xml", get(hn_feed))
        .route("/hn/v0/item/{file}", get(hn_item))
        .route("/articles/{name}", get(article))
        .with_state(Mock { base: base.clone(), flaky_failed: Arc::new(AtomicBool::new(false)) });
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    base
}

/// Items 101 (a story), 102 (a job post), 104 (a story listing its comments before its link)
/// and 105 (a story whose first API lookup fails).
async fn hn_feed(State(Mock { base, .. }): State<Mock>) -> impl IntoResponse {
    let item = |id: u32, name: &str| {
        format!(
            "<item><title>HN {name}</title><link>{base}/articles/{name}</link>\
             <comments>https://news.ycombinator.com/item?id={id}</comments>\
             <description><![CDATA[<a href=\"https://news.ycombinator.com/item?id={id}\">Comments</a>]]></description></item>"
        )
    };
    let body = format!(
        "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Mock HN</title><link>{base}</link>\
         <description>mock</description>{}{}\
         <item><title>HN comments-first</title><comments>https://news.ycombinator.com/item?id=104</comments>\
         <link>{base}/articles/comments-first</link></item>{}\
         </channel></rss>",
        item(101, "story"),
        item(102, "job"),
        item(105, "flaky"),
    );
    ([(header::CONTENT_TYPE, "application/rss+xml")], body)
}

async fn hn_item(State(mock): State<Mock>, UrlPath(file): UrlPath<String>) -> impl IntoResponse {
    let id = file.strip_suffix(".json").unwrap_or(&file).to_owned();
    if id == "105" && !mock.flaky_failed.swap(true, Ordering::SeqCst) {
        return (StatusCode::SERVICE_UNAVAILABLE, "try again").into_response();
    }
    let kind = if id == "102" { "job" } else { "story" };
    let body = format!("{{\"id\":{id},\"type\":\"{kind}\",\"title\":\"item {id}\"}}");
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn rss(State(Mock { base, .. }): State<Mock>) -> impl IntoResponse {
    let body = format!(
        "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Mock RSS</title><link>{base}</link>\
         <description>mock</description>\
         <item><title>Article One</title><link>{base}/articles/a1?utm_source=rss#comments</link></item>\
         <item><title>Article Two</title><link>{base}/articles/a2</link></item>\
         </channel></rss>"
    );
    ([(header::CONTENT_TYPE, "application/rss+xml")], body)
}

async fn atom(State(Mock { base, .. }): State<Mock>) -> impl IntoResponse {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><feed xmlns=\"http://www.w3.org/2005/Atom\">\
         <title>Mock Atom</title><id>urn:mock</id><updated>2026-11-26T00:00:00Z</updated>\
         <entry><title>Article One Again</title><id>urn:a1</id><updated>2026-11-26T00:00:00Z</updated>\
         <link href=\"{base}/articles/a1\"/></entry>\
         <entry><title>Missing Article</title><id>urn:missing</id><updated>2026-11-26T00:00:00Z</updated>\
         <link href=\"{base}/articles/missing\"/></entry>\
         </feed>"
    );
    ([(header::CONTENT_TYPE, "application/atom+xml")], body)
}

async fn article(UrlPath(name): UrlPath<String>) -> impl IntoResponse {
    if name == "missing" {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], article_html(&format!("Story {name}"))).into_response()
}

/// Every article stored by a test, newest first.
pub fn all_articles(app: &App) -> Vec<anten4::db::Article> {
    let now = chrono::Utc::now();
    app.db.list_between(now - chrono::Duration::days(1), now + chrono::Duration::days(1)).unwrap()
}

pub fn fake_claude() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude")
}

/// Stores an article whose body is already extracted.
pub fn seed_article(app: &App, url: &str, original: &str) -> i64 {
    let id = app.db.insert_article(url, "Seeded article", chrono::Utc::now()).unwrap().unwrap();
    app.workspace.write(id, anten4::workspace::Doc::Original, original).unwrap();
    app.workspace.write_context(id, "Seeded article", url).unwrap();
    app.db.finish_extraction(id, None).unwrap();
    id
}

/// Invocations of the fake claude made in the article's directory.
pub fn fake_claude_log(app: &App, id: i64) -> Vec<serde_json::Value> {
    fake_claude_log_in(&app.workspace.dir(id))
}

pub fn fake_claude_log_in(dir: &Path) -> Vec<serde_json::Value> {
    match std::fs::read_to_string(dir.join(".fake-claude-log.jsonl")) {
        Ok(text) => text.lines().map(|line| serde_json::from_str(line).unwrap()).collect(),
        Err(_) => Vec::new(),
    }
}

/// Past and live events of a running job, up to and including the final one.
pub async fn collect_events(app: &App, id: i64, kind: anten4::jobs::JobKind) -> Vec<anten4::jobs::JobEvent> {
    let Some(mut subscription) = app.jobs.subscribe(id, kind) else { return Vec::new() };
    let mut events = subscription.past;
    while events.last().is_none_or(|e| !e.is_final()) {
        events.push(subscription.live.recv().await.unwrap());
    }
    events
}

pub fn joined_text(events: &[anten4::jobs::JobEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            anten4::jobs::JobEvent::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}
