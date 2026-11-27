mod common;

use std::path::Path;
use std::sync::Arc;

use anten4::App;
use anten4::collect::collect_once;
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use reqwest::StatusCode;
use serde_json::{Value, json};

async fn serve(app: Arc<App>) -> String {
    format!("http://{}", common::serve(anten4::api::router(app)).await)
}

/// Reads a whole SSE response into (event, data) pairs.
async fn read_sse(url: &str) -> Vec<(String, Value)> {
    let body = reqwest::get(url).await.unwrap().text().await.unwrap();
    body.split("\n\n")
        .filter_map(|block| {
            let mut event = None;
            let mut data = None;
            for line in block.lines() {
                if let Some(v) = line.strip_prefix("event: ") {
                    event = Some(v.to_owned());
                } else if let Some(v) = line.strip_prefix("data: ") {
                    data = Some(serde_json::from_str(v).unwrap());
                }
            }
            Some((event?, data?))
        })
        .collect()
}

fn sse_text(events: &[(String, Value)]) -> String {
    events.iter().filter(|(e, _)| e == "text").map(|(_, d)| d["text"].as_str().unwrap()).collect()
}

fn at(time: &str) -> DateTime<Utc> {
    time.parse().unwrap()
}

async fn list(base: &str, since: &str, until: &str) -> Value {
    reqwest::get(format!("{base}/api/articles?since={since}&until={until}")).await.unwrap().json().await.unwrap()
}

/// The articles added within an hour of now.
async fn list_around_now(base: &str) -> Value {
    let now = Utc::now();
    let iso = |time: DateTime<Utc>| time.to_rfc3339_opts(SecondsFormat::Secs, true);
    list(base, &iso(now - Duration::hours(1)), &iso(now + Duration::hours(1))).await
}

fn titles(page: &Value) -> Vec<&str> {
    page["articles"].as_array().unwrap().iter().map(|a| a["title"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn lists_the_articles_added_in_a_period() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    for (title, time) in [
        ("previous week", "2026-11-16T10:00:00Z"),
        ("start of the week", "2026-11-23T00:00:00Z"),
        ("middle of the week", "2026-11-25T12:00:00Z"),
        ("start of the next week", "2026-11-30T00:00:00Z"),
    ] {
        app.db.insert_article(&format!("https://example.com/{title}"), title, at(time)).unwrap();
    }
    let base = serve(app).await;

    let week = list(&base, "2026-11-23T00:00:00Z", "2026-11-30T00:00:00Z").await;
    assert_eq!(titles(&week), ["middle of the week", "start of the week"], "since is included, until is not");
    assert_eq!((&week["has_older"], &week["has_newer"]), (&json!(true), &json!(true)));

    let next = list(&base, "2026-11-30T00:00:00Z", "2026-12-07T00:00:00Z").await;
    assert_eq!(titles(&next), ["start of the next week"]);
    assert_eq!((&next["has_older"], &next["has_newer"]), (&json!(true), &json!(false)));

    let earlier = list(&base, "2026-11-02T00:00:00Z", "2026-11-09T00:00:00Z").await;
    assert!(titles(&earlier).is_empty());
    assert_eq!((&earlier["has_older"], &earlier["has_newer"]), (&json!(false), &json!(true)));

    // Offsets other than UTC mean the same instants: Monday 0:00 in Japan.
    let japan = list(&base, "2026-11-23T00:00:00%2B09:00", "2026-11-30T00:00:00%2B09:00").await;
    assert_eq!(titles(&japan), ["middle of the week", "start of the week"]);

    for query in ["", "?since=2026-11-23T00:00:00Z", "?since=2026-11-30T00:00:00Z&until=2026-11-23T00:00:00Z"] {
        let response = reqwest::get(format!("{base}/api/articles{query}")).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{query}");
    }
}

#[tokio::test]
async fn lists_collected_articles_with_sources_and_shows_details() {
    let site = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{site}/rss.xml"), format!("{site}/atom.xml")], common::fake_claude());
    collect_once(&app).await;
    let base = serve(app.clone()).await;

    let page = list_around_now(&base).await;
    let first = page["articles"].as_array().unwrap();
    assert_eq!(first.len(), 3);
    assert_eq!(first[1]["title"], "Article One");
    assert_eq!(first[1]["domain"], "127.0.0.1");
    assert_eq!(
        first[1]["sources"],
        json!([
            { "name": "feed0", "color": common::FEED_COLORS[0] },
            { "name": "feed1", "color": common::FEED_COLORS[1] }
        ])
    );

    let id = first[1]["id"].as_i64().unwrap();
    let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
    assert_eq!(detail["url"], format!("{site}/articles/a1"));
    assert_eq!(detail["sources"], first[1]["sources"]);
    assert_eq!(detail["ad"], Value::Null, "not a Hacker News item");
    assert_eq!(detail["extract"], json!({ "state": "ready", "error": null }));
    assert!(detail["original"].as_str().unwrap().contains(common::ARTICLE_SENTENCE));
    assert_eq!(detail["translation"], Value::Null);
    assert_eq!(detail["summary"], Value::Null);
    assert_eq!(detail["running"], json!({ "translation": false, "summary": false, "chat": false }));
    assert_eq!(detail["workspace"]["dir"], app.workspace.dir(id).display().to_string());
    assert_eq!(detail["workspace"]["session_id"], Value::Null);
    assert!(detail["added_at"].as_str().unwrap().ends_with('Z'));

    let missing = reqwest::get(format!("{base}/api/articles/9999")).await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn adds_articles_by_url() {
    let site = common::mock_site().await;
    let dir = common::scratch_dir();
    let base = serve(common::app(dir.path(), vec![], common::fake_claude())).await;
    let client = reqwest::Client::new();
    let post = |url: String| client.post(format!("{base}/api/articles")).json(&json!({ "url": url })).send();

    let invalid = post("not a url".into()).await.unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert!(invalid.json::<Value>().await.unwrap()["error"].is_string());

    let created = post(format!("{site}/articles/new")).await.unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let id = created.json::<Value>().await.unwrap()["id"].clone();

    let existing = post(format!("{site}/articles/new#again")).await.unwrap();
    assert_eq!(existing.status(), StatusCode::OK);
    assert_eq!(existing.json::<Value>().await.unwrap()["id"], id);

    let page = list_around_now(&base).await;
    assert_eq!(page["articles"][0]["sources"], json!([{ "name": "Manual", "color": null }]));
}

#[tokio::test]
async fn streams_a_generation_and_then_serves_the_result() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "SLOW body.");
    let base = serve(app).await;
    let client = reqwest::Client::new();

    let started = client.post(format!("{base}/api/articles/{id}/generate/translation")).send().await.unwrap();
    assert_eq!(started.status(), StatusCode::ACCEPTED);
    let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
    assert_eq!(detail["running"]["translation"], true);

    let events = read_sse(&format!("{base}/api/articles/{id}/stream/translation")).await;
    assert_eq!(events.last().unwrap().0, "done");
    assert_eq!(sse_text(&events), "fake translation");
    assert!(events.contains(&("stage".to_owned(), json!({ "stage": "polishing" }))), "{events:?}");

    let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
    assert_eq!(detail["translation"], "fake translation (polished)");
    assert_eq!(detail["running"]["translation"], false);

    let again = client.post(format!("{base}/api/articles/{id}/generate/translation")).send().await.unwrap();
    assert_eq!(again.status(), StatusCode::CONFLICT);
    let unknown = client.post(format!("{base}/api/articles/{id}/generate/poem")).send().await.unwrap();
    assert_eq!(unknown.status(), StatusCode::BAD_REQUEST);

    let idle = read_sse(&format!("{base}/api/articles/{id}/stream/summary")).await;
    assert_eq!(idle, [("done".to_owned(), json!({}))]);
}

#[tokio::test]
async fn chats_over_http() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "Body.");
    let base = serve(app).await;
    let client = reqwest::Client::new();

    // SLOW keeps the turn running until the stream below subscribes; a turn that already ended streams only `done`.
    let sent = client.post(format!("{base}/api/articles/{id}/chat")).json(&json!({ "message": "SLOW TOOL hello" })).send();
    assert_eq!(sent.await.unwrap().status(), StatusCode::ACCEPTED);
    let events = read_sse(&format!("{base}/api/articles/{id}/stream/chat")).await;
    assert!(events.contains(&("tool".to_owned(), json!({ "name": "Bash", "input": "echo hi" }))), "{events:?}");
    assert_eq!(events.last().unwrap().0, "done");

    let history: Value = reqwest::get(format!("{base}/api/articles/{id}/chat")).await.unwrap().json().await.unwrap();
    assert_eq!(history["running"], false);
    let messages = history["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"], sse_text(&events));

    let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
    assert!(detail["workspace"]["session_id"].is_string());
}

#[tokio::test]
async fn serves_the_client_for_non_api_paths() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let static_dir: &Path = &app.config.static_dir;
    std::fs::create_dir_all(static_dir).unwrap();
    std::fs::write(static_dir.join("index.html"), "<html>client</html>").unwrap();
    std::fs::write(static_dir.join("app.js"), "console.log(1)").unwrap();
    let base = serve(app).await;

    let page = reqwest::get(format!("{base}/articles/5")).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.text().await.unwrap(), "<html>client</html>");
    assert_eq!(reqwest::get(format!("{base}/app.js")).await.unwrap().text().await.unwrap(), "console.log(1)");

    let api = reqwest::get(format!("{base}/api/nope")).await.unwrap();
    assert_eq!(api.status(), StatusCode::NOT_FOUND);
    assert_eq!(api.json::<Value>().await.unwrap()["error"], "not found");
}

#[tokio::test]
async fn tells_browsers_what_they_may_cache() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let static_dir = app.config.static_dir.clone();
    std::fs::create_dir_all(static_dir.join("_app/immutable")).unwrap();
    std::fs::write(static_dir.join("index.html"), "<html>client</html>").unwrap();
    std::fs::write(static_dir.join("_app/immutable/chunk.abc123.js"), "export {}").unwrap();
    std::fs::write(static_dir.join("_app/version.json"), r#"{"version":"1"}"#).unwrap();
    let base = serve(app).await;

    let cache_control = |path: &'static str| {
        let base = base.clone();
        async move {
            let response = reqwest::get(format!("{base}{path}")).await.unwrap();
            assert!(response.status().is_success() || response.status() == StatusCode::NOT_FOUND, "{path}");
            response.headers()["cache-control"].to_str().unwrap().to_owned()
        }
    };
    // Revalidated on every use, so a new deployment is picked up.
    for path in ["/", "/index.html", "/articles/5", "/_app/version.json"] {
        assert_eq!(cache_control(path).await, "no-cache", "{path}");
    }
    assert_eq!(cache_control("/_app/immutable/chunk.abc123.js").await, "public, max-age=31536000, immutable");
    for path in ["/api/articles?since=2026-11-23T00:00:00Z&until=2026-11-30T00:00:00Z", "/api/articles/1", "/api/nope"] {
        assert_eq!(cache_control(path).await, "no-store", "{path}");
    }
}
