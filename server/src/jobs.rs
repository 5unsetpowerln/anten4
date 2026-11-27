//! Running Claude jobs, one per (article, kind). A job keeps every event it
//! produced so a client that subscribes late still receives the whole output.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use tokio::sync::broadcast;

use crate::claude::ClaudeEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    Translation,
    Summary,
    Chat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEvent {
    Text(String),
    Tool { name: String, input: String },
    /// The job moved to a later stage, e.g. polishing the draft it streamed.
    Stage(String),
    Done,
    Error(String),
}

impl JobEvent {
    pub fn is_final(&self) -> bool {
        matches!(self, Self::Done | Self::Error(_))
    }
}

impl JobEvent {
    /// What clients of the job see of a claude event; the tokens used are not part of the output.
    pub fn from_claude(event: ClaudeEvent) -> Option<Self> {
        match event {
            ClaudeEvent::Text(text) => Some(Self::Text(text)),
            ClaudeEvent::Tool { name, input } => Some(Self::Tool { name, input }),
            ClaudeEvent::Usage(_) => None,
        }
    }
}

type Key = (i64, JobKind);

struct Job {
    events: Vec<JobEvent>,
    sender: broadcast::Sender<JobEvent>,
}

const CHANNEL_CAPACITY: usize = 1 << 14;

#[derive(Default, Clone)]
pub struct Jobs(Arc<Mutex<HashMap<Key, Job>>>);

pub struct Subscription {
    pub past: Vec<JobEvent>,
    pub live: broadcast::Receiver<JobEvent>,
}

impl Jobs {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Job>> {
        self.0.lock().expect("jobs mutex poisoned")
    }

    /// Registers a job, or returns None when one of the same key is already running.
    pub fn start(&self, article_id: i64, kind: JobKind) -> Option<JobGuard> {
        let key = (article_id, kind);
        let mut jobs = self.lock();
        if jobs.contains_key(&key) {
            return None;
        }
        let (sender, _) = broadcast::channel(CHANNEL_CAPACITY);
        jobs.insert(key, Job { events: Vec::new(), sender });
        Some(JobGuard { jobs: self.clone(), key, finished: false })
    }

    pub fn is_running(&self, article_id: i64, kind: JobKind) -> bool {
        self.lock().contains_key(&(article_id, kind))
    }

    /// Past events and the live receiver are taken under one lock, so no event is lost or repeated.
    pub fn subscribe(&self, article_id: i64, kind: JobKind) -> Option<Subscription> {
        self.lock()
            .get(&(article_id, kind))
            .map(|job| Subscription { past: job.events.clone(), live: job.sender.subscribe() })
    }
}

/// Owned by the task running the job. Dropping it without `finish` (e.g. on panic)
/// still ends the job with an error so it never stays "running" forever.
pub struct JobGuard {
    jobs: Jobs,
    key: Key,
    finished: bool,
}

impl JobGuard {
    pub fn emit(&self, event: JobEvent) {
        if let Some(job) = self.jobs.lock().get_mut(&self.key) {
            job.events.push(event.clone());
            let _ = job.sender.send(event);
        }
    }

    /// Ends the job with `Done` or `Error`. Persist the result before calling this:
    /// once the job is gone, clients read the saved state.
    pub fn finish(mut self, event: JobEvent) {
        debug_assert!(event.is_final());
        self.finished = true;
        if let Some(job) = self.jobs.lock().remove(&self.key) {
            let _ = job.sender.send(event);
        }
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.finished {
            if let Some(job) = self.jobs.lock().remove(&self.key) {
                let _ = job.sender.send(JobEvent::Error("the job was aborted".into()));
            }
        }
    }
}
