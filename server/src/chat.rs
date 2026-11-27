//! Chat with Claude Code about an article. Each article has one Claude Code
//! session whose working directory is the article directory, so the user can
//! also continue it from a terminal with `claude --resume <session id>`.

use std::sync::Arc;

use chrono::Utc;
use uuid::Uuid;

use crate::App;
use crate::claude;
use crate::db::{Article, Role};
use crate::error::AppError;
use crate::jobs::{JobEvent, JobGuard, JobKind};
use crate::usage::{Meter, RunKind};
use crate::workspace;

/// Saves the user's message and starts Claude's reply in the background.
pub fn send(app: &Arc<App>, id: i64, message: &str) -> Result<(), AppError> {
    let article = app.db.get_article(id)?.ok_or(AppError::NotFound)?;
    let message = message.trim().to_owned();
    if message.is_empty() {
        return Err(AppError::BadRequest("the message is empty".into()));
    }
    let job = app.jobs.start(id, JobKind::Chat).ok_or(AppError::Conflict("a reply is still being written"))?;
    app.db.add_chat_message(id, Role::User, &message, Utc::now())?;
    let app = app.clone();
    tokio::spawn(async move {
        let stored = match reply(&app, &article, &message, &job).await {
            Ok(text) => app.db.add_chat_message(id, Role::Assistant, &text, Utc::now()).map(|_| JobEvent::Done),
            Err(e) => {
                let message = format!("{e:#}");
                app.db.add_chat_message(id, Role::Error, &message, Utc::now()).map(|_| JobEvent::Error(message))
            }
        };
        job.finish(stored.unwrap_or_else(|e| JobEvent::Error(format!("{e:#}"))));
    });
    Ok(())
}

async fn reply(app: &App, article: &Article, message: &str, job: &JobGuard) -> anyhow::Result<String> {
    app.workspace.write_context(article.id, &article.title, &article.url)?;
    let new_session = Uuid::new_v4().to_string();
    let mut args: Vec<String> = ["--safe-mode", "--permission-mode", "bypassPermissions"].map(String::from).into();
    match &article.session_id {
        Some(existing) => args.extend(["--resume".into(), existing.clone()]),
        // The appended system prompt is recorded with the session and applies to every resumed turn.
        None => args.extend([
            "--session-id".into(),
            new_session.clone(),
            "--append-system-prompt".into(),
            workspace::context(&article.title, &article.url),
        ]),
    }
    if let Some(model) = &app.config.claude.chat_model {
        args.extend(["--model".into(), model.clone()]);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let meter = Meter { db: &app.db, usage: &app.usage, kind: RunKind::Chat, article_id: article.id };
    let outcome = claude::run(&app.config.claude, &app.workspace.dir(article.id), &args, &[], message, &meter, |event| {
        if let Some(event) = JobEvent::from_claude(event) {
            job.emit(event);
        }
    })
    .await?;
    // Saved only after a successful turn, so a failed first turn never leaves an id that cannot be resumed.
    if article.session_id.is_none() {
        app.db.set_session_id(article.id, &new_session)?;
    }
    Ok(outcome.streamed)
}
