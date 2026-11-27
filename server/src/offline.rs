//! Downloading articles to read them offline. A selection (a period and sources) picks the
//! articles. One run at a time generates their missing translations and summaries in parallel,
//! reports each document's stage and tokens as they change, and can be cancelled at once.

use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::AbortHandle;

use crate::App;
use crate::db::Article;
use crate::error::AppError;
use crate::generate::{self, Generation, Progress};
use crate::jobs::{JobEvent, Subscription};
use crate::usage::Tokens;
use crate::workspace::Doc;

const GENERATIONS: [Generation; 2] = [Generation::Translation, Generation::Summary];

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Selection {
    pub since: DateTime<Utc>,
    pub until: DateTime<Utc>,
    /// An article is selected when it was found in any of these sources.
    pub sources: Vec<String>,
}

impl Selection {
    /// The selected articles, newest first.
    pub fn articles(&self, app: &App) -> Result<Vec<Article>, AppError> {
        if self.since >= self.until {
            return Err(AppError::BadRequest("since must be earlier than until".into()));
        }
        if self.sources.is_empty() {
            return Err(AppError::BadRequest("select at least one source".into()));
        }
        let articles = app.db.list_between(self.since, self.until)?;
        let ids: Vec<i64> = articles.iter().map(|article| article.id).collect();
        let sources = app.db.sources(&ids)?;
        let selected = |article: &Article| {
            sources.get(&article.id).is_some_and(|names| names.iter().any(|name| self.sources.contains(name)))
        };
        Ok(articles.into_iter().filter(selected).collect())
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Status {
    pub articles: usize,
    /// Articles whose body could not be fetched; they are saved with their title and link only.
    pub without_body: usize,
    /// Translations and summaries that exist, and those still to be generated.
    pub generated: usize,
    pub missing: usize,
}

pub fn status(app: &App, selection: &Selection) -> Result<Status, AppError> {
    let articles = selection.articles(app)?;
    let mut status = Status { articles: articles.len(), without_body: 0, generated: 0, missing: 0 };
    for article in &articles {
        if !app.workspace.has(article.id, Doc::Original) {
            status.without_body += 1;
            continue;
        }
        for generation in GENERATIONS {
            if app.workspace.has(article.id, generation.doc()) {
                status.generated += 1;
            } else {
                status.missing += 1;
            }
        }
    }
    Ok(status)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    /// Waiting for a generation slot.
    Waiting,
    Drafting,
    Polishing,
    Done,
    Failed,
    Cancelled,
}

/// One translation or summary to generate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub article_id: i64,
    pub title: String,
    pub kind: Generation,
    pub state: TaskState,
    /// Tokens used so far, updated as each API request starts and ends. Zero for a generation
    /// that was started from the article's page, which this run only waits for.
    pub tokens: Tokens,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub selection: Selection,
    pub tasks: Vec<Task>,
    /// True once every task ended or the run was cancelled.
    pub finished: bool,
}

#[derive(Default)]
struct Current {
    run: Option<Run>,
    abort: Option<AbortHandle>,
}

/// The latest run, kept after it finishes so a client that comes back can see how it ended.
pub struct Offline {
    current: Mutex<Current>,
    changes: broadcast::Sender<()>,
}

impl Default for Offline {
    fn default() -> Self {
        Self { current: Mutex::default(), changes: broadcast::channel(64).0 }
    }
}

impl Offline {
    fn lock(&self) -> MutexGuard<'_, Current> {
        self.current.lock().expect("offline mutex poisoned")
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changes.subscribe()
    }

    pub fn run(&self) -> Option<Run> {
        self.lock().run.clone()
    }

    fn changed(&self) {
        let _ = self.changes.send(());
    }

    /// Changes a task of the running run. A cancelled run is left as the cancel left it.
    fn update_task(&self, index: usize, change: impl FnOnce(&mut Task)) {
        {
            let mut current = self.lock();
            let Some(run) = current.run.as_mut().filter(|run| !run.finished) else { return };
            change(&mut run.tasks[index]);
        }
        self.changed();
    }

    fn finish(&self) {
        if let Some(run) = self.lock().run.as_mut() {
            run.finished = true;
        }
        self.changed();
    }
}

/// Starts generating the selection's missing translations and summaries; refused while another run goes on.
pub fn start(app: &Arc<App>, selection: Selection) -> Result<Run, AppError> {
    let mut tasks = Vec::new();
    for article in selection.articles(app)? {
        if !app.workspace.has(article.id, Doc::Original) {
            continue;
        }
        for kind in GENERATIONS {
            if !app.workspace.has(article.id, kind.doc()) {
                tasks.push(Task {
                    article_id: article.id,
                    title: article.title.clone(),
                    kind,
                    state: TaskState::Waiting,
                    tokens: Tokens::default(),
                    error: None,
                });
            }
        }
    }
    let run = Run { selection, tasks, finished: false };
    {
        let mut current = app.offline.lock();
        if current.run.as_ref().is_some_and(|run| !run.finished) {
            return Err(AppError::Conflict("a download is already being prepared"));
        }
        current.run = Some(run.clone());
        current.abort = Some(tokio::spawn(generate_all(app.clone(), run.tasks.len())).abort_handle());
    }
    app.offline.changed();
    Ok(run)
}

/// Stops the run at once: the Claude processes it started are killed when their tasks are dropped,
/// so the documents being written are not saved, and the waiting ones never start.
pub fn cancel(app: &App) -> Result<Run, AppError> {
    let run = {
        let mut current = app.offline.lock();
        let abort = current.abort.take();
        let Some(run) = current.run.as_mut().filter(|run| !run.finished) else {
            return Err(AppError::Conflict("no download is being prepared"));
        };
        if let Some(abort) = abort {
            abort.abort();
        }
        for task in &mut run.tasks {
            if matches!(task.state, TaskState::Waiting | TaskState::Drafting | TaskState::Polishing) {
                task.state = TaskState::Cancelled;
            }
        }
        run.finished = true;
        run.clone()
    };
    app.offline.changed();
    Ok(run)
}

/// Runs the tasks as many at a time as there are generation slots. Articles opened meanwhile
/// queue for the same slots, so they wait for at most one running document.
async fn generate_all(app: Arc<App>, count: usize) {
    let parallel = app.config.claude.max_concurrent_generations;
    stream::iter(0..count).for_each_concurrent(parallel, |index| generate_one(&app, index)).await;
    app.offline.finish();
}

async fn generate_one(app: &App, index: usize) {
    let Some((id, kind)) = app.offline.run().map(|run| (run.tasks[index].article_id, run.tasks[index].kind)) else {
        return;
    };
    let set_state = |state| app.offline.update_task(index, |task| task.state = state);
    let outcome = match generate::prepare(app, id, kind) {
        Ok(Some(prepared)) => {
            prepared
                .run(app, |progress| match progress {
                    Progress::Drafting => set_state(TaskState::Drafting),
                    Progress::Polishing => set_state(TaskState::Polishing),
                    Progress::Tokens(tokens) => app.offline.update_task(index, |task| task.tokens = tokens),
                })
                .await
        }
        Ok(None) => follow_job(app, id, kind, set_state).await,
        // Generated since the run was planned, e.g. from the article's page.
        Err(AppError::Conflict(_)) if app.workspace.has(id, kind.doc()) => Ok(()),
        Err(AppError::Conflict(message)) => Err(message.to_owned()),
        Err(e) => Err(e.to_string()),
    };
    app.offline.update_task(index, |task| match outcome {
        Ok(()) => task.state = TaskState::Done,
        Err(message) => {
            task.state = TaskState::Failed;
            task.error = Some(message);
        }
    });
}

/// Waits for the same generation started from the article's page and takes its outcome.
async fn follow_job(app: &App, id: i64, kind: Generation, set_state: impl Fn(TaskState)) -> Result<(), String> {
    let Some(Subscription { past, mut live }) = app.jobs.subscribe(id, kind.job()) else {
        // It ended between the check and the subscription.
        return if app.workspace.has(id, kind.doc()) { Ok(()) } else { Err("the generation failed".into()) };
    };
    set_state(TaskState::Drafting);
    let mut events = past.into_iter();
    loop {
        let event = match events.next() {
            Some(event) => event,
            None => match live.recv().await {
                Ok(event) => event,
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => {
                    return if app.workspace.has(id, kind.doc()) { Ok(()) } else { Err("the generation ended".into()) };
                }
            },
        };
        match event {
            JobEvent::Stage(_) => set_state(TaskState::Polishing),
            JobEvent::Done => return Ok(()),
            JobEvent::Error(message) => return Err(message),
            JobEvent::Text(_) | JobEvent::Tool { .. } => {}
        }
    }
}
