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

fn args_of(call: &serde_json::Value) -> Vec<&str> {
    call["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect()
}

#[tokio::test]
async fn saves_translation_and_summary_polished_by_yomiyasu() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "Some article text.");

    start(&app, id, Generation::Translation).unwrap();
    start(&app, id, Generation::Summary).unwrap();
    wait_until_finished(&app, id, JobKind::Translation).await;
    wait_until_finished(&app, id, JobKind::Summary).await;

    assert_eq!(app.workspace.read(id, Doc::Translation).unwrap().as_deref(), Some("fake translation (polished)"));
    assert_eq!(app.workspace.read(id, Doc::Summary).unwrap().as_deref(), Some("fake summary (polished)"));

    // The drafts are written without tools in the article directory...
    let log = common::fake_claude_log(&app, id);
    assert_eq!(log.len(), 2);
    for call in &log {
        let args = args_of(call);
        assert!(args.contains(&"--safe-mode"), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--tools", ""]), "no tools: {args:?}");
        assert!(args.contains(&"--no-session-persistence"), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--model", "haiku"]), "{args:?}");
        assert_eq!(call["cwd"].as_str().unwrap(), app.workspace.dir(id).canonicalize().unwrap().to_str().unwrap());
        assert!(call["prompt"].as_str().unwrap().contains("Some article text."));
    }

    // ...and polished in a directory of their own, with tools limited to reading, writing and yomiyasu's checks.
    let skill = app.config.claude.yomiyasu_skill_dir.display().to_string();
    for (doc, draft) in [(Doc::Translation, "fake translation"), (Doc::Summary, "fake summary")] {
        let dir = app.workspace.yomiyasu_dir(id, doc);
        assert_eq!(std::fs::read_to_string(dir.join("draft.md")).unwrap(), draft);
        assert!(dir.join(".yomiyasu/fake-record").exists(), "records stay in the polishing directory");
        let log = common::fake_claude_log_in(&dir);
        assert_eq!(log.len(), 1);
        let args = args_of(&log[0]);
        assert!(args.contains(&"--safe-mode"), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--tools", "Read,Write,Edit,Bash"]), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--permission-mode", "acceptEdits"]), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--permission-prompts", "none"]), "{args:?}");
        let allowed = &args[args.iter().position(|a| *a == "--allowedTools").unwrap() + 1..];
        assert_eq!(
            allowed,
            [
                "Read".to_owned(),
                format!("Bash(python3 {skill}/scripts/yomiyasu_lint.py *)"),
                format!("Bash(python3 {skill}/scripts/yomiyasu_check.py *)"),
            ]
        );
        assert_eq!(log[0]["cwd"].as_str().unwrap(), dir.canonicalize().unwrap().to_str().unwrap());
        assert!(log[0]["prompt"].as_str().unwrap().contains(&format!("{skill}/SKILL.md")));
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
    assert!(events.contains(&JobEvent::Stage("polishing".into())), "{events:?}");
    let draft = common::joined_text(&events);
    assert_eq!(draft, "fake translation", "only the draft is streamed");
    let saved = app.workspace.read(id, Doc::Translation).unwrap().unwrap();
    assert_eq!(saved, format!("{draft} (polished)"));
}

#[tokio::test]
async fn saves_nothing_when_yomiyasu_cannot_verify_the_polished_text() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/a", "UNVERIFIED article.");

    start(&app, id, Generation::Translation).unwrap();
    let events = common::collect_events(&app, id, JobKind::Translation).await;

    assert!(
        matches!(events.last(), Some(JobEvent::Error(m)) if m.contains("yomiyasu could not verify")),
        "{events:?}"
    );
    assert_eq!(app.workspace.read(id, Doc::Translation).unwrap(), None, "the draft is not saved instead");
    assert!(start(&app, id, Generation::Translation).is_ok(), "the user can retry");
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
