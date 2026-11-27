//! What anten4 spends on Claude Code: the tokens of every claude run, by kind
//! and model, and the latest plan utilization the CLI reports. Utilization is
//! account-wide, so it also covers Claude used outside anten4; tokens cannot be
//! turned into utilization because the plan's weighting and limits are not public.

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::broadcast;
use tracing::warn;

use crate::db::Db;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RunKind {
    Translation,
    Summary,
    /// Polishing a translation or summary with yomiyasu.
    Polish,
    Chat,
}

impl RunKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Translation => "translation",
            Self::Summary => "summary",
            Self::Polish => "polish",
            Self::Chat => "chat",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    pub input: i64,
    pub output: i64,
    pub cache_creation: i64,
    pub cache_read: i64,
}

impl Tokens {
    pub fn total(&self) -> i64 {
        self.input + self.output + self.cache_creation + self.cache_read
    }

    pub fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_creation += other.cache_creation;
        self.cache_read += other.cache_read;
    }
}

/// One usage window of the plan (e.g. `seven_day`), as last reported by the CLI.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanWindow {
    pub name: String,
    /// From 0 to 1.
    pub utilization: f64,
    pub resets_at: DateTime<Utc>,
    pub status: String,
    pub observed_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct Breakdown {
    pub name: String,
    pub tokens: Tokens,
    pub total: i64,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub tokens: Tokens,
    pub total: i64,
    pub by_kind: Vec<Breakdown>,
    pub by_model: Vec<Breakdown>,
    /// When the first run was recorded; null before any.
    pub counting_since: Option<DateTime<Utc>>,
    pub plan: Vec<PlanWindow>,
}

/// Tells subscribers (the usage stream) that something was recorded.
pub struct Usage {
    changes: broadcast::Sender<()>,
}

impl Default for Usage {
    fn default() -> Self {
        Self { changes: broadcast::channel(64).0 }
    }
}

impl Usage {
    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changes.subscribe()
    }

    fn changed(&self) {
        let _ = self.changes.send(());
    }
}

/// Records what one claude run used, for `kind` and the article it ran for.
pub struct Meter<'a> {
    pub db: &'a Db,
    pub usage: &'a Usage,
    pub kind: RunKind,
    pub article_id: i64,
}

impl Meter<'_> {
    /// Statistics must not fail the run they describe, so storage errors are only logged.
    pub fn run_finished(&self, models: &[(String, Tokens)]) {
        let now = Utc::now();
        for (model, tokens) in models {
            if let Err(e) = self.db.add_usage(self.kind.as_str(), self.article_id, model, tokens, now) {
                warn!(error = format!("{e:#}"), "failed to record token usage");
            }
        }
        self.usage.changed();
    }

    pub fn plan_observed(&self, windows: &[PlanWindow]) {
        for window in windows {
            if let Err(e) = self.db.set_plan_window(window) {
                warn!(error = format!("{e:#}"), "failed to record plan utilization");
            }
        }
        self.usage.changed();
    }
}

/// What the runs for one article used.
#[derive(Debug, Serialize)]
pub struct ArticleUsage {
    pub tokens: Tokens,
    pub total: i64,
    pub by_kind: Vec<Breakdown>,
}

fn breakdown(rows: Vec<(String, Tokens)>) -> Vec<Breakdown> {
    rows.into_iter().map(|(name, tokens)| Breakdown { total: tokens.total(), name, tokens }).collect()
}

fn sum(rows: &[Breakdown]) -> Tokens {
    let mut tokens = Tokens::default();
    for row in rows {
        tokens.add(&row.tokens);
    }
    tokens
}

pub fn summary(db: &Db) -> anyhow::Result<Summary> {
    let by_kind = breakdown(db.usage_by("kind", None)?);
    let tokens = sum(&by_kind);
    Ok(Summary {
        total: tokens.total(),
        tokens,
        by_kind,
        by_model: breakdown(db.usage_by("model", None)?),
        counting_since: db.first_usage_at()?,
        plan: db.plan_windows()?,
    })
}

pub fn for_article(db: &Db, article_id: i64) -> anyhow::Result<ArticleUsage> {
    let by_kind = breakdown(db.usage_by("kind", Some(article_id))?);
    let tokens = sum(&by_kind);
    Ok(ArticleUsage { total: tokens.total(), tokens, by_kind })
}
