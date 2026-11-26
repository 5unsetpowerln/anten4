//! Runs the real `claude` CLI (logged in, on PATH). Ignored by default because
//! it uses the subscription and takes about a minute:
//! `cargo test --test real_claude -- --ignored`

mod common;

use anten4::App;
use anten4::db::Role;
use anten4::generate::{Generation, start};
use anten4::jobs::{JobEvent, JobKind};
use anten4::workspace::Doc;

const ARTICLE: &str = "# The lighthouse keeper\n\n\
    The old lighthouse on the northern cape was automated in 1998. Its last keeper, who had \
    lived there for thirty years, said the hardest part of the job was not the storms but the \
    silence. Today the light is controlled from a city office two hundred kilometres away.\n\n\
    The secret code of this article is ZEBRA-7781.\n";

fn has_kana(text: &str) -> bool {
    text.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c))
}

fn real_app(dir: &std::path::Path) -> std::sync::Arc<App> {
    let mut config = common::config(dir, vec![], "claude".into());
    config.claude.generation_model = "haiku".into();
    config.claude.chat_model = Some("haiku".into());
    App::new(config).unwrap()
}

#[tokio::test]
#[ignore]
async fn real_claude_translates_and_summarizes_into_japanese() {
    let dir = common::scratch_dir();
    let app = real_app(dir.path());
    let id = common::seed_article(&app, "https://example.com/lighthouse", ARTICLE);

    start(&app, id, Generation::Translation).unwrap();
    start(&app, id, Generation::Summary).unwrap();
    let translation_events = common::collect_events(&app, id, JobKind::Translation).await;
    let summary_events = common::collect_events(&app, id, JobKind::Summary).await;

    assert_eq!(translation_events.last(), Some(&JobEvent::Done), "{translation_events:?}");
    assert_eq!(summary_events.last(), Some(&JobEvent::Done), "{summary_events:?}");
    let translation = app.workspace.read(id, Doc::Translation).unwrap().unwrap();
    let summary = app.workspace.read(id, Doc::Summary).unwrap().unwrap();
    assert!(has_kana(&translation), "{translation}");
    assert!(has_kana(&summary), "{summary}");
    assert!(translation.contains("ZEBRA-7781"), "{translation}");
}

#[tokio::test]
#[ignore]
async fn real_claude_reads_the_workspace_and_resumes_the_session() {
    let dir = common::scratch_dir();
    let app = real_app(dir.path());
    let id = common::seed_article(&app, "https://example.com/lighthouse", ARTICLE);

    anten4::chat::send(&app, id, "Read original.md and tell me the secret code written in it. Reply with the code only.")
        .unwrap();
    let first = common::collect_events(&app, id, JobKind::Chat).await;
    assert_eq!(first.last(), Some(&JobEvent::Done), "{first:?}");
    assert!(first.iter().any(|e| matches!(e, JobEvent::Tool { .. })), "the code is only in the file: {first:?}");

    anten4::chat::send(&app, id, "What was the code you found? Reply with the code only, without using any tools.")
        .unwrap();
    let second = common::collect_events(&app, id, JobKind::Chat).await;
    assert_eq!(second.last(), Some(&JobEvent::Done), "{second:?}");

    let replies: Vec<String> = app
        .db
        .chat_messages(id)
        .unwrap()
        .into_iter()
        .filter(|m| m.role == Role::Assistant)
        .map(|m| m.content)
        .collect();
    assert_eq!(replies.len(), 2);
    assert!(replies[0].contains("ZEBRA-7781"), "{replies:?}");
    assert!(replies[1].contains("ZEBRA-7781"), "{replies:?}");
    assert!(app.db.get_article(id).unwrap().unwrap().session_id.is_some());
}
