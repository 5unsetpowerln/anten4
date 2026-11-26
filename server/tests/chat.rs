mod common;

use std::time::Duration;

use anten4::App;
use anten4::chat::send;
use anten4::db::Role;
use anten4::error::AppError;
use anten4::jobs::{JobEvent, JobKind};

async fn wait_for_reply(app: &App, id: i64) {
    while app.jobs.is_running(id, JobKind::Chat) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn args_of(call: &serde_json::Value) -> Vec<String> {
    call["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_owned()).collect()
}

fn value_after(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).map(|i| args[i + 1].clone())
}

#[tokio::test]
async fn continues_one_session_per_article() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/story", "Body.");

    send(&app, id, "first question").unwrap();
    wait_for_reply(&app, id).await;
    send(&app, id, "second question").unwrap();
    wait_for_reply(&app, id).await;

    let messages: Vec<_> = app.db.chat_messages(id).unwrap().into_iter().map(|m| (m.role, m.content)).collect();
    assert_eq!(
        messages,
        [
            (Role::User, "first question".to_owned()),
            (Role::Assistant, "new reply to: first question".to_owned()),
            (Role::User, "second question".to_owned()),
            (Role::Assistant, "resumed reply to: second question".to_owned()),
        ]
    );

    let log = common::fake_claude_log(&app, id);
    let (first, second) = (args_of(&log[0]), args_of(&log[1]));
    let session_id = value_after(&first, "--session-id").expect("first turn starts a session");
    assert!(value_after(&first, "--append-system-prompt").unwrap().contains("https://example.com/story"));
    for args in [&first, &second] {
        assert!(args.contains(&"--safe-mode".to_owned()), "{args:?}");
        assert_eq!(value_after(args, "--permission-mode").as_deref(), Some("bypassPermissions"));
    }
    assert_eq!(value_after(&second, "--resume"), Some(session_id.clone()));
    assert_eq!(value_after(&second, "--session-id"), None);
    assert_eq!(app.db.get_article(id).unwrap().unwrap().session_id, Some(session_id));
    assert_eq!(log[1]["cwd"].as_str().unwrap(), app.workspace.dir(id).canonicalize().unwrap().to_str().unwrap());
}

#[tokio::test]
async fn streams_tool_use_and_saves_every_message_of_the_turn() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/story", "Body.");

    send(&app, id, "TOOL check it").unwrap();
    let events = common::collect_events(&app, id, JobKind::Chat).await;

    assert!(events.contains(&JobEvent::Tool { name: "Bash".into(), input: "echo hi".into() }), "{events:?}");
    assert_eq!(events.last(), Some(&JobEvent::Done));
    let saved = app.db.chat_messages(id).unwrap().pop().unwrap();
    assert_eq!(saved.role, Role::Assistant);
    assert_eq!(saved.content, "Checking.\n\nnew reply to: TOOL check it");
    assert_eq!(common::joined_text(&events), saved.content, "subagent output is not streamed");
}

#[tokio::test]
async fn refuses_a_second_message_while_replying() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/story", "Body.");

    send(&app, id, "SLOW question").unwrap();
    assert!(matches!(send(&app, id, "another"), Err(AppError::Conflict(_))));
    wait_for_reply(&app, id).await;
    assert!(send(&app, id, "after the reply").is_ok());
    wait_for_reply(&app, id).await;
    assert_eq!(app.db.chat_messages(id).unwrap().len(), 4);
}

#[tokio::test]
async fn saves_a_failed_reply_as_an_error_and_keeps_no_session() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/story", "Body.");

    send(&app, id, "FAIL now").unwrap();
    let events = common::collect_events(&app, id, JobKind::Chat).await;

    assert!(matches!(events.last(), Some(JobEvent::Error(m)) if m.contains("fake failure")), "{events:?}");
    let saved = app.db.chat_messages(id).unwrap().pop().unwrap();
    assert_eq!(saved.role, Role::Error);
    assert!(saved.content.contains("fake failure"));
    assert_eq!(app.db.get_article(id).unwrap().unwrap().session_id, None);
}

#[tokio::test]
async fn rejects_an_empty_message() {
    let dir = common::scratch_dir();
    let app = common::app(dir.path(), vec![], common::fake_claude());
    let id = common::seed_article(&app, "https://example.com/story", "Body.");

    assert!(matches!(send(&app, id, "  \n "), Err(AppError::BadRequest(_))));
    assert!(matches!(send(&app, id + 1, "hello"), Err(AppError::NotFound)));
    assert!(app.db.chat_messages(id).unwrap().is_empty());
}
