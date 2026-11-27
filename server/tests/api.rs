mod common;

use std::path::Path;
use std::sync::Arc;

use anten4::App;
use anten4::collect::collect_once;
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

#[tokio::test]
async fn lists_articles_page_by_page_and_shows_details() {
    let site = common::mock_site().await;
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![format!("{site}/rss.xml"), format!("{site}/atom.xml")], common::fake_claude());
    collect_once(&app).await;
    let base = serve(app.clone()).await;

    let page: Value = reqwest::get(format!("{base}/api/articles?limit=2")).await.unwrap().json().await.unwrap();
    let first = page["articles"].as_array().unwrap();
    assert_eq!(first.len(), 2);
    assert_eq!(first[1]["title"], "Article One");
    assert_eq!(first[1]["domain"], "127.0.0.1");
    assert_eq!(
        first[1]["sources"],
        json!([
            { "name": "feed0", "color": common::FEED_COLORS[0] },
            { "name": "feed1", "color": common::FEED_COLORS[1] }
        ])
    );
    assert_eq!(page["next_before"], first[1]["id"]);

    let rest: Value = reqwest::get(format!("{base}/api/articles?limit=2&before={}", page["next_before"]))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rest["articles"].as_array().unwrap().len(), 1);
    assert_eq!(rest["next_before"], Value::Null);

    let id = first[1]["id"].as_i64().unwrap();
    let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
    assert_eq!(detail["url"], format!("{site}/articles/a1"));
    assert_eq!(detail["sources"], first[1]["sources"]);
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

    let list: Value = reqwest::get(format!("{base}/api/articles")).await.unwrap().json().await.unwrap();
    assert_eq!(list["articles"][0]["sources"], json!([{ "name": "Manual", "color": null }]));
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

    let sent = client.post(format!("{base}/api/articles/{id}/chat")).json(&json!({ "message": "TOOL hello" })).send();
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
