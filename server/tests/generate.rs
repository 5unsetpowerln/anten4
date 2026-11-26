mod common;

use std::time::Duration;

use anten4::error::AppError;
use anten4::generate::{Generation, start};
use anten4::jobs::{JobEvent, JobKind};
use anten4::workspace::Doc;

async fn wait_until_finished(app: &anten4::App, id: i64, kind: JobKind) {
    while app.jobs.is_running(id, kind) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn saves_translation_and_summary_generated_without_tools() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "Some article text.");

    start(&app, id, Generation::Translation).unwrap();
    start(&app, id, Generation::Summary).unwrap();
    wait_until_finished(&app, id, JobKind::Translation).await;
    wait_until_finished(&app, id, JobKind::Summary).await;

    assert_eq!(app.workspace.read(id, Doc::Translation).unwrap().as_deref(), Some("fake translation"));
    assert_eq!(app.workspace.read(id, Doc::Summary).unwrap().as_deref(), Some("fake summary"));

    let log = common::fake_claude_log(&app, id);
    assert_eq!(log.len(), 2);
    for call in &log {
        let args: Vec<&str> = call["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        assert!(args.contains(&"--safe-mode"), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--tools", ""]), "no tools: {args:?}");
        assert!(args.contains(&"--no-session-persistence"), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--model", "haiku"]), "{args:?}");
        assert_eq!(call["cwd"].as_str().unwrap(), app.workspace.dir(id).canonicalize().unwrap().to_str().unwrap());
        assert!(call["prompt"].as_str().unwrap().contains("Some article text."));
    }
}

#[tokio::test]
async fn late_subscriber_receives_the_whole_output() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "SLOW article.");

    start(&app, id, Generation::Translation).unwrap();
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(app.jobs.is_running(id, JobKind::Translation));
    let events = common::collect_events(&app, id, JobKind::Translation).await;

    assert_eq!(events.last(), Some(&JobEvent::Done));
    let saved = app.workspace.read(id, Doc::Translation).unwrap().unwrap();
    assert_eq!(common::joined_text(&events), saved);
}

#[tokio::test]
async fn starting_twice_runs_claude_once_and_then_refuses() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "SLOW article.");

    start(&app, id, Generation::Translation).unwrap();
    start(&app, id, Generation::Translation).unwrap();
    wait_until_finished(&app, id, JobKind::Translation).await;

    assert_eq!(common::fake_claude_log(&app, id).len(), 1);
    assert!(matches!(start(&app, id, Generation::Translation), Err(AppError::Conflict(_))));
}

#[tokio::test]
async fn reports_a_failed_generation_and_saves_nothing() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "SLOW FAIL article.");

    start(&app, id, Generation::Summary).unwrap();
    let events = common::collect_events(&app, id, JobKind::Summary).await;

    assert!(matches!(events.last(), Some(JobEvent::Error(message)) if message.contains("fake failure")), "{events:?}");
    assert_eq!(app.workspace.read(id, Doc::Summary).unwrap(), None);
    // After a failure the user can retry.
    assert!(start(&app, id, Generation::Summary).is_ok());
}

#[tokio::test]
async fn refuses_to_generate_without_an_article_body() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = app.db.insert_article("https://example.com/b", "No body", chrono::Utc::now()).unwrap().unwrap();

    assert!(matches!(start(&app, id, Generation::Translation), Err(AppError::Conflict(_))));
    assert!(matches!(start(&app, id + 1, Generation::Translation), Err(AppError::NotFound)));
}
