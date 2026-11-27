mod common;

use std::time::Duration;

use anten4::App;
use anten4::chat::send;
use anten4::generate::{Generation, start};
use anten4::jobs::JobKind;
use futures_util::StreamExt;
use serde_json::{Value, json};

async fn wait_for(app: &App, id: i64, kind: JobKind) {
    while app.jobs.is_running(id, kind) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The fake claude's tokens for a run whose result is `text`.
fn fake_tokens(text: &str) -> Value {
    json!({ "input": 10, "output": text.len(), "cache_creation": 100, "cache_read": 1000 })
}

fn total(text: &str) -> usize {
    10 + text.len() + 100 + 1000
}

#[tokio::test]
async fn counts_the_tokens_of_every_run_by_kind_and_model() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "Body.");
    let base = format!("http://{}", common::serve(anten4::api::router(app.clone())).await);

    let empty: Value = reqwest::get(format!("{base}/api/usage")).await.unwrap().json().await.unwrap();
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["counting_since"], Value::Null);
    assert_eq!(empty["plan"], json!([]));

    start(&app, id, Generation::Translation).unwrap();
    wait_for(&app, id, JobKind::Translation).await;
    // A failed run used tokens too.
    send(&app, id, "FAIL please").unwrap();
    wait_for(&app, id, JobKind::Chat).await;

    let usage: Value = reqwest::get(format!("{base}/api/usage")).await.unwrap().json().await.unwrap();
    let kind = |name: &str| usage["by_kind"].as_array().unwrap().iter().find(|k| k["name"] == name).cloned();
    assert_eq!(kind("translation").unwrap()["tokens"], fake_tokens("fake translation"));
    assert_eq!(kind("polish").unwrap()["tokens"], fake_tokens("done"));
    assert_eq!(kind("chat").unwrap()["tokens"], fake_tokens("fake failure"));
    assert_eq!(kind("summary"), None);
    let expected = total("fake translation") + total("done") + total("fake failure");
    assert_eq!(usage["total"], expected);
    assert_eq!(usage["tokens"]["output"], "fake translation".len() + "done".len() + "fake failure".len());

    let models: Vec<(String, i64)> = usage["by_model"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["name"].as_str().unwrap().to_owned(), m["total"].as_i64().unwrap()))
        .collect();
    assert_eq!(
        models,
        [
            ("haiku".to_owned(), (total("fake translation") + total("done")) as i64),
            ("fake-default".to_owned(), total("fake failure") as i64),
        ],
        "the generation model for drafts and polishing, the CLI default for chat; largest first"
    );
    assert!(usage["counting_since"].is_string());

    let plan = &usage["plan"][0];
    assert_eq!((plan["name"].as_str(), plan["utilization"].as_f64()), (Some("seven_day"), Some(0.25)));
    assert_eq!(plan["resets_at"], "2026-11-30T00:53:20Z", "resetsAt 1796000000 as a UTC time");
    assert_eq!(usage["plan"].as_array().unwrap().len(), 1, "a window keeps only its latest report");
}

#[tokio::test]
async fn streams_the_usage_again_after_each_run() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "Body.");
    let base = format!("http://{}", common::serve(anten4::api::router(app.clone())).await);

    let response = reqwest::get(format!("{base}/api/usage/stream")).await.unwrap();
    let mut body = response.bytes_stream();
    let mut buffer = String::new();
    // Reads the next `usage` event's data.
    let mut next_usage = async || -> Value {
        loop {
            if let Some(end) = buffer.find("\n\n") {
                let block: String = buffer.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|l| l.strip_prefix("data: ")) {
                    if block.contains("event: usage") {
                        return serde_json::from_str(data).unwrap();
                    }
                }
                continue;
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), body.next()).await.unwrap().unwrap().unwrap();
            buffer.push_str(std::str::from_utf8(&chunk).unwrap());
        }
    };

    assert_eq!(next_usage().await["total"], 0, "sent on connect");
    send(&app, id, "hello").unwrap();
    let mut latest = next_usage().await;
    while latest["total"] == 0 {
        latest = next_usage().await;
    }
    assert_eq!(latest["total"], total("new reply to: hello"));
}

#[tokio::test]
async fn counts_the_tokens_of_each_article_separately() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let translated = common::seed_article(&app, "https://example.com/a", "Body.");
    let chatted = common::seed_article(&app, "https://example.com/b", "Body.");
    let untouched = common::seed_article(&app, "https://example.com/c", "Body.");
    let base = format!("http://{}", common::serve(anten4::api::router(app.clone())).await);

    start(&app, translated, Generation::Translation).unwrap();
    wait_for(&app, translated, JobKind::Translation).await;
    send(&app, chatted, "hello").unwrap();
    wait_for(&app, chatted, JobKind::Chat).await;

    let usage = async |id: i64| -> Value {
        let detail: Value = reqwest::get(format!("{base}/api/articles/{id}")).await.unwrap().json().await.unwrap();
        detail["usage"].clone()
    };
    let kinds = |usage: &Value| -> Vec<(String, Value)> {
        usage["by_kind"].as_array().unwrap().iter().map(|k| (k["name"].as_str().unwrap().to_owned(), k["tokens"].clone())).collect()
    };

    let first = usage(translated).await;
    assert_eq!(first["total"], total("fake translation") + total("done"));
    let mut first_kinds = kinds(&first);
    first_kinds.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        first_kinds,
        [("polish".to_owned(), fake_tokens("done")), ("translation".to_owned(), fake_tokens("fake translation"))]
    );

    let second = usage(chatted).await;
    assert_eq!(second["total"], total("new reply to: hello"));
    assert_eq!(kinds(&second), [("chat".to_owned(), fake_tokens("new reply to: hello"))]);

    let third = usage(untouched).await;
    assert_eq!((&third["total"], &third["by_kind"]), (&json!(0), &json!([])));

    let all: Value = reqwest::get(format!("{base}/api/usage")).await.unwrap().json().await.unwrap();
    assert_eq!(all["total"], total("fake translation") + total("done") + total("new reply to: hello"));
}
