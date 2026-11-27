use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use anyhow::Context;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::Serialize;

use crate::usage::{PlanWindow, Tokens};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS articles (
    id INTEGER PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    added_at TEXT NOT NULL,
    extract_state TEXT NOT NULL DEFAULT 'pending',
    extract_error TEXT,
    session_id TEXT,
    hn_id INTEGER,
    ad INTEGER
);
CREATE INDEX IF NOT EXISTS articles_added_at ON articles(added_at);
CREATE TABLE IF NOT EXISTS chat_messages (
    id INTEGER PRIMARY KEY,
    article_id INTEGER NOT NULL REFERENCES articles(id),
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS chat_messages_article ON chat_messages(article_id, id);
CREATE TABLE IF NOT EXISTS claude_usage (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    kind TEXT NOT NULL,
    article_id INTEGER NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL,
    cache_creation_tokens INTEGER NOT NULL,
    cache_read_tokens INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plan_windows (
    name TEXT PRIMARY KEY,
    utilization REAL NOT NULL,
    resets_at TEXT NOT NULL,
    status TEXT NOT NULL,
    observed_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS article_sources (
    article_id INTEGER NOT NULL REFERENCES articles(id),
    source TEXT NOT NULL,
    PRIMARY KEY (article_id, source)
);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtractState {
    Pending,
    Ready,
    Failed,
}

impl ExtractState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> rusqlite::Result<Self> {
        match s {
            "pending" => Ok(Self::Pending),
            "ready" => Ok(Self::Ready),
            "failed" => Ok(Self::Failed),
            other => Err(rusqlite::Error::InvalidColumnType(0, other.to_owned(), rusqlite::types::Type::Text)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Article {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub added_at: DateTime<Utc>,
    pub extract_state: ExtractState,
    pub extract_error: Option<String>,
    pub session_id: Option<String>,
    /// The Hacker News item the article was found as, if any.
    pub hn_id: Option<i64>,
    /// Whether the article is an ad (a Hacker News job post); None until checked, and for non-HN articles.
    pub ad: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    Error,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Error => "error",
        }
    }

    fn parse(s: &str) -> rusqlite::Result<Self> {
        match s {
            "user" => Ok(Self::User),
            "assistant" => Ok(Self::Assistant),
            "error" => Ok(Self::Error),
            other => Err(rusqlite::Error::InvalidColumnType(0, other.to_owned(), rusqlite::types::Type::Text)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub id: i64,
    pub role: Role,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

pub struct Db(Mutex<Connection>);

fn timestamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_timestamp(s: &str) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

const ARTICLE_COLUMNS: &str = "id, url, title, added_at, extract_state, extract_error, session_id, hn_id, ad";

fn article_from_row(row: &Row) -> rusqlite::Result<Article> {
    Ok(Article {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        added_at: parse_timestamp(&row.get::<_, String>(3)?)?,
        extract_state: ExtractState::parse(&row.get::<_, String>(4)?)?,
        extract_error: row.get(5)?,
        session_id: row.get(6)?,
        hn_id: row.get(7)?,
        ad: row.get(8)?,
    })
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self(Mutex::new(conn)))
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().expect("database mutex poisoned")
    }

    /// Returns the new id, or None when the URL is already stored.
    pub fn insert_article(&self, url: &str, title: &str, now: DateTime<Utc>) -> anyhow::Result<Option<i64>> {
        let conn = self.conn();
        let inserted = conn.execute(
            "INSERT INTO articles (url, title, added_at) VALUES (?1, ?2, ?3) ON CONFLICT(url) DO NOTHING",
            params![url, title, timestamp(now)],
        )?;
        Ok((inserted == 1).then(|| conn.last_insert_rowid()))
    }

    pub fn find_by_url(&self, url: &str) -> anyhow::Result<Option<i64>> {
        Ok(self
            .conn()
            .query_row("SELECT id FROM articles WHERE url = ?1", [url], |row| row.get(0))
            .optional()?)
    }

    pub fn get_article(&self, id: i64) -> anyhow::Result<Option<Article>> {
        Ok(self
            .conn()
            .query_row(&format!("SELECT {ARTICLE_COLUMNS} FROM articles WHERE id = ?1"), [id], article_from_row)
            .optional()?)
    }

    // Timestamps are stored in one fixed RFC 3339 format (see `timestamp`), so comparing the
    // strings compares the times.

    /// Articles added at or after `since` and before `until`, newest first.
    pub fn list_between(&self, since: DateTime<Utc>, until: DateTime<Utc>) -> anyhow::Result<Vec<Article>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ARTICLE_COLUMNS} FROM articles WHERE added_at >= ?1 AND added_at < ?2 ORDER BY id DESC"
        ))?;
        let rows = stmt.query_map(params![timestamp(since), timestamp(until)], article_from_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn has_added_before(&self, time: DateTime<Utc>) -> anyhow::Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM articles WHERE added_at < ?1)";
        Ok(self.conn().query_row(sql, [timestamp(time)], |row| row.get(0))?)
    }

    pub fn has_added_since(&self, time: DateTime<Utc>) -> anyhow::Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM articles WHERE added_at >= ?1)";
        Ok(self.conn().query_row(sql, [timestamp(time)], |row| row.get(0))?)
    }

    /// Links the article to its Hacker News item, unless it already is.
    pub fn set_hn_id(&self, article_id: i64, hn_id: i64) -> anyhow::Result<()> {
        self.conn().execute("UPDATE articles SET hn_id = ?2 WHERE id = ?1 AND hn_id IS NULL", params![article_id, hn_id])?;
        Ok(())
    }

    /// Articles linked to a Hacker News item whose type has not been checked yet, as (id, item id).
    pub fn unchecked_hn_items(&self) -> anyhow::Result<Vec<(i64, i64)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, hn_id FROM articles WHERE hn_id IS NOT NULL AND ad IS NULL ORDER BY id")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_ad(&self, article_id: i64, ad: bool) -> anyhow::Result<()> {
        self.conn().execute("UPDATE articles SET ad = ?2 WHERE id = ?1", params![article_id, ad])?;
        Ok(())
    }

    pub fn add_usage(
        &self,
        kind: &str,
        article_id: i64,
        model: &str,
        tokens: &Tokens,
        at: DateTime<Utc>,
    ) -> anyhow::Result<()> {
        self.conn().execute(
            "INSERT INTO claude_usage (at, kind, article_id, model, input_tokens, output_tokens, \
             cache_creation_tokens, cache_read_tokens) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                timestamp(at),
                kind,
                article_id,
                model,
                tokens.input,
                tokens.output,
                tokens.cache_creation,
                tokens.cache_read
            ],
        )?;
        Ok(())
    }

    /// Token totals grouped by `column` (`kind` or `model`), largest total first;
    /// only the runs for one article when `article_id` is given.
    pub fn usage_by(&self, column: &str, article_id: Option<i64>) -> anyhow::Result<Vec<(String, Tokens)>> {
        anyhow::ensure!(matches!(column, "kind" | "model"), "cannot group usage by {column}");
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {column}, SUM(input_tokens), SUM(output_tokens), SUM(cache_creation_tokens), \
             SUM(cache_read_tokens) FROM claude_usage WHERE ?1 IS NULL OR article_id = ?1 GROUP BY {column} \
             ORDER BY SUM(input_tokens + output_tokens + cache_creation_tokens + cache_read_tokens) DESC, {column}"
        ))?;
        let rows = stmt.query_map([article_id], |row| {
            Ok((
                row.get(0)?,
                Tokens { input: row.get(1)?, output: row.get(2)?, cache_creation: row.get(3)?, cache_read: row.get(4)? },
            ))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn first_usage_at(&self) -> anyhow::Result<Option<DateTime<Utc>>> {
        let first: Option<String> = self.conn().query_row("SELECT MIN(at) FROM claude_usage", [], |row| row.get(0))?;
        Ok(first.map(|t| parse_timestamp(&t)).transpose()?)
    }

    /// Keeps only the latest report of each plan window.
    pub fn set_plan_window(&self, window: &PlanWindow) -> anyhow::Result<()> {
        self.conn().execute(
            "INSERT INTO plan_windows (name, utilization, resets_at, status, observed_at) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT(name) DO UPDATE SET utilization = ?2, resets_at = ?3, status = ?4, observed_at = ?5",
            params![
                window.name,
                window.utilization,
                timestamp(window.resets_at),
                window.status,
                timestamp(window.observed_at)
            ],
        )?;
        Ok(())
    }

    pub fn plan_windows(&self) -> anyhow::Result<Vec<PlanWindow>> {
        let conn = self.conn();
        let mut stmt =
            conn.prepare("SELECT name, utilization, resets_at, status, observed_at FROM plan_windows ORDER BY name")?;
        let rows = stmt.query_map([], |row| {
            Ok(PlanWindow {
                name: row.get(0)?,
                utilization: row.get(1)?,
                resets_at: parse_timestamp(&row.get::<_, String>(2)?)?,
                status: row.get(3)?,
                observed_at: parse_timestamp(&row.get::<_, String>(4)?)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Records that the article was found in `source` (a feed name, or the manual source).
    pub fn add_source(&self, article_id: i64, source: &str) -> anyhow::Result<()> {
        self.conn().execute(
            "INSERT INTO article_sources (article_id, source) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![article_id, source],
        )?;
        Ok(())
    }

    /// The sources of each article, in the order they were first recorded.
    pub fn sources(&self, article_ids: &[i64]) -> anyhow::Result<HashMap<i64, Vec<String>>> {
        let mut sources: HashMap<i64, Vec<String>> = HashMap::new();
        if article_ids.is_empty() {
            return Ok(sources);
        }
        let conn = self.conn();
        let placeholders = vec!["?"; article_ids.len()].join(", ");
        let mut stmt = conn.prepare(&format!(
            "SELECT article_id, source FROM article_sources WHERE article_id IN ({placeholders}) ORDER BY rowid"
        ))?;
        let rows = stmt.query_map(params_from_iter(article_ids), |row| Ok((row.get(0)?, row.get(1)?)))?;
        for row in rows {
            let (id, source) = row?;
            sources.entry(id).or_default().push(source);
        }
        Ok(sources)
    }

    pub fn pending_extractions(&self) -> anyhow::Result<Vec<(i64, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT id, url FROM articles WHERE extract_state = 'pending' ORDER BY id")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn finish_extraction(&self, id: i64, error: Option<&str>) -> anyhow::Result<()> {
        let state = if error.is_some() { ExtractState::Failed } else { ExtractState::Ready };
        self.conn().execute(
            "UPDATE articles SET extract_state = ?1, extract_error = ?2 WHERE id = ?3",
            params![state.as_str(), error, id],
        )?;
        Ok(())
    }

    pub fn set_title(&self, id: i64, title: &str) -> anyhow::Result<()> {
        self.conn().execute("UPDATE articles SET title = ?1 WHERE id = ?2", params![title, id])?;
        Ok(())
    }

    pub fn set_session_id(&self, id: i64, session_id: &str) -> anyhow::Result<()> {
        self.conn().execute("UPDATE articles SET session_id = ?1 WHERE id = ?2", params![session_id, id])?;
        Ok(())
    }

    pub fn add_chat_message(&self, article_id: i64, role: Role, content: &str, now: DateTime<Utc>) -> anyhow::Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO chat_messages (article_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![article_id, role.as_str(), content, timestamp(now)],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn chat_messages(&self, article_id: i64) -> anyhow::Result<Vec<ChatMessage>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, role, content, created_at FROM chat_messages WHERE article_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([article_id], |row| {
            Ok(ChatMessage {
                id: row.get(0)?,
                role: Role::parse(&row.get::<_, String>(1)?)?,
                content: row.get(2)?,
                created_at: parse_timestamp(&row.get::<_, String>(3)?)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
