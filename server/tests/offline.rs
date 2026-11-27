mod common;

use std::time::{Duration, Instant};

use anten4::App;
use anten4::error::AppError;
use anten4::generate::{self, Generation};
use anten4::jobs::JobKind;
use anten4::offline::{self, Run, Selection, Status, TaskState};
use anten4::usage::Tokens;
use anten4::workspace::Doc;
use chrono::{Duration as Span, Utc};
use futures_util::StreamExt;
use serde_json::{Value, json};

/// Stores an article added `hours_ago`, found in `source`, with `original` as its extracted body
/// or, without one, as an article whose body could not be fetched. The app lists articles in the
/// order they were stored, so tests store older articles first, as collecting does.
fn article(app: &App, name: &str, hours_ago: i64, source: &str, original: Option<&str>) -> i64 {
    let url = format!("https://example.com/{name}");
    let id = app.db.insert_article(&url, name, Utc::now() - Span::hours(hours_ago)).unwrap().unwrap();
    app.db.add_source(id, source).unwrap();
    match original {
        Some(text) => {
            app.workspace.write(id, Doc::Original, text).unwrap();
            app.db.finish_extraction(id, None).unwrap();
        }
        None => app.db.finish_extraction(id, Some("404 Not Found")).unwrap(),
    }
    id
}

/// The last day, from the given sources.
fn last_day(sources: &[&str]) -> Selection {
    Selection {
        since: Utc::now() - Span::days(1),
        until: Utc::now() + Span::minutes(1),
        sources: sources.iter().map(|s| s.to_string()).collect(),
    }
}

/// Every state of the run from now until it finishes, as the stream of changes reports it.
async fn follow(app: &App) -> Vec<Run> {
    let mut changes = app.offline.subscribe();
    let mut seen = vec![app.offline.run().unwrap()];
    while !seen.last().unwrap().finished {
        let _ = tokio::time::timeout(Duration::from_secs(10), changes.recv()).await.expect("the run stalled");
        seen.push(app.offline.run().unwrap());
    }
    seen
}

/// What one fake claude run that answers `result` uses, as the fake reports it.
fn fake_run(result: &str) -> Tokens {
    Tokens { input: 10, output: result.len() as i64, cache_creation: 100, cache_read: 1000 }
}

fn plus(a: Tokens, b: Tokens) -> Tokens {
    let mut sum = a;
    sum.add(&b);
    sum
}

fn is_running(pid: i64) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        // The state follows the parenthesized command name; Z is a zombie that has already exited.
        .is_ok_and(|stat| stat.rsplit_once(')').is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z')))
}

#[tokio::test]
async fn counts_the_selected_articles_and_their_documents() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let translated = article(&app, "translated", 1, "feed0", Some("Body."));
    app.workspace.write(translated, Doc::Translation, "Translated.").unwrap();
    article(&app, "untranslated", 2, "feed1", Some("Body."));
    article(&app, "unfetched", 3, "feed0", None);
    article(&app, "last-week", 24 * 7, "feed0", Some("Body."));
    article(&app, "manual", 1, "Manual", Some("Body."));

    let status = |sources: &[&str]| offline::status(&app, &last_day(sources)).unwrap();
    assert_eq!(status(&["feed0"]), Status { articles: 2, without_body: 1, generated: 1, missing: 1 });
    assert_eq!(status(&["feed0", "feed1"]), Status { articles: 3, without_body: 1, generated: 1, missing: 3 });
    assert_eq!(status(&["Manual"]), Status { articles: 1, without_body: 0, generated: 0, missing: 2 });

    assert!(matches!(offline::status(&app, &last_day(&[])), Err(AppError::BadRequest(_))));
    let backwards = Selection { since: Utc::now(), until: Utc::now() - Span::days(1), ..last_day(&["feed0"]) };
    assert!(matches!(offline::status(&app, &backwards), Err(AppError::BadRequest(_))));
}

#[tokio::test]
async fn generates_missing_documents_in_parallel_with_their_stage_and_tokens() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    // SLOW keeps each draft streaming for about a second, so the two slots are busy at once.
    let second = article(&app, "second", 2, "feed0", Some("SLOW second body."));
    let first = article(&app, "first", 1, "feed0", Some("SLOW first body."));
    app.workspace.write(first, Doc::Translation, "Translated.").unwrap();
    article(&app, "elsewhere", 1, "feed1", Some("SLOW not selected."));

    let run = offline::start(&app, last_day(&["feed0"])).unwrap();
    let planned: Vec<_> = run.tasks.iter().map(|task| (task.article_id, task.kind, task.state)).collect();
    assert_eq!(
        planned,
        [
            (first, Generation::Summary, TaskState::Waiting),
            (second, Generation::Translation, TaskState::Waiting),
            (second, Generation::Summary, TaskState::Waiting),
        ],
        "only the missing documents of the selected articles, newest first"
    );
    assert!(
        matches!(offline::start(&app, last_day(&["feed1"])), Err(AppError::Conflict(_))),
        "one run at a time"
    );

    let seen = follow(&app).await;
    let drafting = |run: &Run| run.tasks.iter().filter(|task| task.state == TaskState::Drafting).count();
    assert_eq!(seen.iter().map(drafting).max(), Some(2), "two documents are drafted at once, as many as the slots");
    assert!(
        seen.iter().flat_map(|run| &run.tasks).any(|task| task.state == TaskState::Drafting && task.tokens.input > 0),
        "tokens are reported while a document is being written"
    );
    assert!(seen.iter().flat_map(|run| &run.tasks).any(|task| task.state == TaskState::Polishing));

    // Each document took a draft and a polishing run, which answers "done".
    let done = seen.last().unwrap();
    for task in &done.tasks {
        assert_eq!(task.state, TaskState::Done, "{task:?}");
        let draft = if task.kind == Generation::Translation { "fake translation" } else { "fake summary" };
        assert_eq!(task.tokens, plus(fake_run(draft), fake_run("done")), "{task:?}");
    }
    assert_eq!(app.workspace.read(first, Doc::Summary).unwrap().as_deref(), Some("fake summary (polished)"));
    assert_eq!(app.workspace.read(second, Doc::Translation).unwrap().as_deref(), Some("fake translation (polished)"));
    assert_eq!(offline::status(&app, &last_day(&["feed0"])).unwrap().missing, 0);
    assert!(offline::start(&app, last_day(&["feed1"])).is_ok(), "a finished run makes way for the next");
}

#[tokio::test]
async fn cancelling_stops_claude_at_once_and_saves_nothing() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    // HANG makes the fake claude wait after the request starts until it is killed.
    let ids: Vec<i64> = (0..3).map(|i| article(&app, &format!("hang{i}"), 1, "feed0", Some("HANG body."))).collect();

    offline::start(&app, last_day(&["feed0"])).unwrap();
    let started = Instant::now();
    let pids = loop {
        let pids: Vec<i64> =
            ids.iter().flat_map(|&id| common::fake_claude_log(&app, id)).map(|call| call["pid"].as_i64().unwrap()).collect();
        if pids.len() == 2 {
            break pids;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "the drafts did not start");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(pids.iter().all(|&pid| is_running(pid)));

    let run = offline::cancel(&app).unwrap();
    assert!(run.finished);
    assert!(run.tasks.iter().all(|task| task.state == TaskState::Cancelled), "{:?}", run.tasks);

    let cancelled = Instant::now();
    while pids.iter().any(|&pid| is_running(pid)) {
        assert!(cancelled.elapsed() < Duration::from_secs(1), "claude kept running after the cancel");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let calls: usize = ids.iter().map(|&id| common::fake_claude_log(&app, id).len()).sum();
    assert_eq!(calls, 2, "the waiting documents never started");
    for &id in &ids {
        assert!(!app.workspace.has(id, Doc::Translation) && !app.workspace.has(id, Doc::Summary));
        assert!(!app.jobs.is_running(id, JobKind::Translation) && !app.jobs.is_running(id, JobKind::Summary));
    }
    assert_eq!(app.offline.run().unwrap().tasks, run.tasks, "nothing changes after the cancel");
    assert!(matches!(offline::cancel(&app), Err(AppError::Conflict(_))));
}

#[tokio::test]
async fn waits_for_a_document_started_from_the_article_page() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = article(&app, "opened", 1, "feed0", Some("SLOW opened body."));
    generate::start(&app, id, Generation::Translation).unwrap();

    offline::start(&app, last_day(&["feed0"])).unwrap();
    let done = follow(&app).await.pop().unwrap();
    assert!(done.tasks.iter().all(|task| task.state == TaskState::Done), "{:?}", done.tasks);
    let translation = done.tasks.iter().find(|task| task.kind == Generation::Translation).unwrap();
    assert_eq!(translation.tokens, Tokens::default(), "the article page's run is not counted here");
    assert_eq!(common::fake_claude_log(&app, id).len(), 2, "the translation was drafted once");
}

#[tokio::test]
async fn serves_sources_runs_and_the_bundle_over_http() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec!["http://127.0.0.1:9/a.xml".into(), "http://127.0.0.1:9/b.xml".into()], common::fake_claude());
    let unfetched = article(&app, "unfetched", 2, "feed1", None);
    let selected = article(&app, "selected", 1, "feed1", Some("Selected body."));
    app.workspace.write(selected, Doc::Translation, "Translated.").unwrap();
    app.workspace.write(selected, Doc::Summary, "Summarized.").unwrap();
    article(&app, "other", 1, "feed0", Some("Other body."));
    let base = format!("http://{}", common::serve(anten4::api::router(app.clone())).await);
    let client = reqwest::Client::new();

    let sources: Value = client.get(format!("{base}/api/sources")).send().await.unwrap().json().await.unwrap();
    assert_eq!(
        sources,
        json!([
            { "name": "feed0", "color": common::FEED_COLORS[0] },
            { "name": "feed1", "color": common::FEED_COLORS[1] },
            { "name": "Manual", "color": null },
        ])
    );

    let selection = json!(last_day(&["feed1"]));
    let bundle: Value =
        client.post(format!("{base}/api/offline/bundle")).json(&selection).send().await.unwrap().json().await.unwrap();
    let articles = bundle["articles"].as_array().unwrap();
    assert_eq!(articles.len(), 2, "{bundle}");
    assert_eq!(articles[0]["id"], selected);
    assert_eq!(articles[0]["sources"], json!([{ "name": "feed1", "color": common::FEED_COLORS[1] }]));
    assert_eq!(
        (&articles[0]["original"], &articles[0]["translation"], &articles[0]["summary"]),
        (&json!("Selected body."), &json!("Translated."), &json!("Summarized."))
    );
    assert_eq!(articles[1]["id"], unfetched);
    assert_eq!(articles[1]["original"], Value::Null);

    let status: Value =
        client.post(format!("{base}/api/offline/status")).json(&selection).send().await.unwrap().json().await.unwrap();
    assert_eq!(status, json!({ "articles": 2, "without_body": 1, "generated": 2, "missing": 0 }));
    let empty = json!(last_day(&[]));
    let response = client.post(format!("{base}/api/offline/bundle")).json(&empty).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);

    // The stream sends the latest run on connect: none yet, then the started one.
    let mut stream = client.get(format!("{base}/api/offline/stream")).send().await.unwrap().bytes_stream();
    let first = String::from_utf8(stream.next().await.unwrap().unwrap().to_vec()).unwrap();
    assert!(first.starts_with("event: run\ndata: null"), "{first}");
    let response = client.post(format!("{base}/api/offline/run")).json(&selection).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::ACCEPTED);
    let next = String::from_utf8(stream.next().await.unwrap().unwrap().to_vec()).unwrap();
    assert!(next.contains("\"selection\""), "{next}");
    // With nothing to generate, the run finishes at once and there is nothing left to cancel.
    loop {
        let run: Value = client.get(format!("{base}/api/offline/run")).send().await.unwrap().json().await.unwrap();
        if run["finished"] == json!(true) {
            assert_eq!(run["tasks"], json!([]));
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let response = client.post(format!("{base}/api/offline/cancel")).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
}
