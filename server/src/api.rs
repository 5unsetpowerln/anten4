use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use futures_util::stream::{self, BoxStream, Stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_stream::wrappers::BroadcastStream;
use tower_http::services::{ServeDir, ServeFile};

use crate::App;
use crate::db::{Article, ChatMessage, ExtractState};
use crate::error::AppError;
use crate::extract::normalize_url;
use crate::generate::Generation;
use crate::jobs::{JobEvent, JobKind, Subscription};
use crate::workspace::Doc;
use crate::config::MANUAL_SOURCE;
use crate::offline::{self, Selection};
use crate::{chat, collect, generate, usage};

/// The API under `/api`; every other path serves the single-page client.
pub fn router(app: Arc<App>) -> Router {
    let static_dir = &app.config.static_dir;
    let client = ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));
    Router::new()
        .route("/api/articles", get(list).post(add))
        .route("/api/articles/{id}", get(detail))
        .route("/api/articles/{id}/generate/{kind}", post(start_generation))
        .route("/api/articles/{id}/stream/{kind}", get(stream_job))
        .route("/api/articles/{id}/chat", get(chat_history).post(send_chat))
        .route("/api/sources", get(sources))
        .route("/api/offline/status", post(offline_status))
        .route("/api/offline/run", get(offline_run).post(start_offline_run))
        .route("/api/offline/cancel", post(cancel_offline_run))
        .route("/api/offline/stream", get(stream_offline_run))
        .route("/api/offline/bundle", post(offline_bundle))
        .route("/api/usage", get(usage_summary))
        .route("/api/usage/stream", get(stream_usage))
        .route("/api/{*rest}", any(|| async { AppError::NotFound }))
        .fallback_service(client)
        .with_state(app)
        .layer(middleware::from_fn(cache_control))
}

/// Build files named after their content never change. Everything else of the client is
/// revalidated on every use, so a new deployment reaches browsers that loaded an older one.
/// API responses describe changing state and are never stored.
async fn cache_control(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let policy = if path.starts_with("/api/") {
        "no-store"
    } else if path.starts_with("/_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = next.run(request).await;
    response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static(policy));
    response
}

#[derive(Serialize)]
struct ArticleSummary {
    id: i64,
    title: String,
    url: String,
    domain: String,
    added_at: DateTime<Utc>,
    sources: Vec<Source>,
    /// True for Hacker News job posts; null until checked and for articles not from Hacker News.
    ad: Option<bool>,
}

/// Where the article was found: a feed, or the manual source for articles added by URL.
#[derive(Serialize)]
struct Source {
    name: String,
    /// The configured feed color; null for the manual source and feeds no longer configured.
    color: Option<String>,
}

/// Summaries of `articles` in the same order, with their sources fetched in one query.
fn summarize(app: &App, articles: &[Article]) -> anyhow::Result<Vec<ArticleSummary>> {
    let ids: Vec<i64> = articles.iter().map(|a| a.id).collect();
    let mut sources = app.db.sources(&ids)?;
    Ok(articles
        .iter()
        .map(|article| {
            let domain = url::Url::parse(&article.url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_owned()))
                .unwrap_or_default();
            let sources = sources
                .remove(&article.id)
                .unwrap_or_default()
                .into_iter()
                .map(|name| Source { color: app.config.source_color(&name).map(str::to_owned), name })
                .collect();
            ArticleSummary {
                id: article.id,
                title: article.title.clone(),
                url: article.url.clone(),
                domain,
                added_at: article.added_at,
                sources,
                ad: article.ad,
            }
        })
        .collect())
}

#[derive(Deserialize)]
struct ListQuery {
    since: DateTime<Utc>,
    until: DateTime<Utc>,
}

/// Every article added in [since, until), newest first, and whether any were added before or after it.
async fn list(State(app): State<Arc<App>>, Query(query): Query<ListQuery>) -> Result<Json<Value>, AppError> {
    if query.since >= query.until {
        return Err(AppError::BadRequest("since must be earlier than until".into()));
    }
    let articles = summarize(&app, &app.db.list_between(query.since, query.until)?)?;
    Ok(Json(json!({
        "articles": articles,
        "has_older": app.db.has_added_before(query.since)?,
        "has_newer": app.db.has_added_since(query.until)?,
    })))
}

#[derive(Deserialize)]
struct AddRequest {
    url: String,
}

async fn add(State(app): State<Arc<App>>, Json(request): Json<AddRequest>) -> Result<(StatusCode, Json<Value>), AppError> {
    let url = normalize_url(&request.url).map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    let (id, new) = collect::add_url(&app, &url).await?;
    let status = if new { StatusCode::CREATED } else { StatusCode::OK };
    Ok((status, Json(json!({ "id": id }))))
}

#[derive(Serialize)]
struct ArticleDetail {
    #[serde(flatten)]
    article: ArticleSummary,
    extract: Extract,
    original: Option<String>,
    translation: Option<String>,
    summary: Option<String>,
    running: Running,
    workspace: WorkspaceInfo,
    /// Tokens used by this article's runs (generation, polishing and chat).
    usage: usage::ArticleUsage,
}

#[derive(Serialize)]
struct Extract {
    state: ExtractState,
    error: Option<String>,
}

#[derive(Serialize)]
struct Running {
    translation: bool,
    summary: bool,
    chat: bool,
}

#[derive(Serialize)]
struct WorkspaceInfo {
    dir: String,
    session_id: Option<String>,
}

async fn detail(State(app): State<Arc<App>>, Path(id): Path<i64>) -> Result<Json<ArticleDetail>, AppError> {
    let article = app.db.get_article(id)?.ok_or(AppError::NotFound)?;
    let running = |kind| app.jobs.is_running(id, kind);
    let summary = summarize(&app, std::slice::from_ref(&article))?.pop().expect("one summary per article");
    Ok(Json(ArticleDetail {
        article: summary,
        extract: Extract { state: article.extract_state, error: article.extract_error.clone() },
        original: app.workspace.read(id, Doc::Original)?,
        translation: app.workspace.read(id, Doc::Translation)?,
        summary: app.workspace.read(id, Doc::Summary)?,
        running: Running {
            translation: running(JobKind::Translation),
            summary: running(JobKind::Summary),
            chat: running(JobKind::Chat),
        },
        workspace: WorkspaceInfo { dir: app.workspace.dir(id).display().to_string(), session_id: article.session_id },
        usage: usage::for_article(&app.db, id)?,
    }))
}

async fn start_generation(
    State(app): State<Arc<App>>,
    Path((id, generation)): Path<(i64, Generation)>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    generate::start(&app, id, generation)?;
    Ok((StatusCode::ACCEPTED, Json(json!({}))))
}

/// Replays what the running job has produced so far, then streams the rest
/// and closes after the final event. Without a running job it sends `done` at once.
async fn stream_job(
    State(app): State<Arc<App>>,
    Path((id, kind)): Path<(i64, JobKind)>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let events: BoxStream<'static, JobEvent> = match app.jobs.subscribe(id, kind) {
        None => stream::once(async { JobEvent::Done }).boxed(),
        Some(Subscription { past, live }) => stream::iter(past)
            .chain(BroadcastStream::new(live).filter_map(|event| async move { event.ok() }))
            .boxed(),
    };
    let until_final = events.scan(false, |ended, event| {
        let item = (!*ended).then(|| {
            *ended = event.is_final();
            Ok(sse_event(event))
        });
        async move { item }
    });
    Sse::new(until_final).keep_alive(KeepAlive::default())
}

fn sse_event(event: JobEvent) -> Event {
    let (name, data) = match event {
        JobEvent::Text(text) => ("text", json!({ "text": text })),
        JobEvent::Tool { name, input } => ("tool", json!({ "name": name, "input": input })),
        JobEvent::Stage(stage) => ("stage", json!({ "stage": stage })),
        JobEvent::Done => ("done", json!({})),
        JobEvent::Error(message) => ("error", json!({ "message": message })),
    };
    Event::default().event(name).data(data.to_string())
}

/// Every source an article can come from: the configured feeds, then the manual source.
async fn sources(State(app): State<Arc<App>>) -> Json<Vec<Source>> {
    let feeds = app.config.feeds.iter().map(|feed| Source { name: feed.name.clone(), color: Some(feed.color.clone()) });
    Json(feeds.chain([Source { name: MANUAL_SOURCE.to_owned(), color: None }]).collect())
}

async fn offline_status(
    State(app): State<Arc<App>>,
    Json(selection): Json<Selection>,
) -> Result<Json<offline::Status>, AppError> {
    Ok(Json(offline::status(&app, &selection)?))
}

/// The latest run, or null before the first one.
async fn offline_run(State(app): State<Arc<App>>) -> Json<Option<offline::Run>> {
    Json(app.offline.run())
}

async fn start_offline_run(
    State(app): State<Arc<App>>,
    Json(selection): Json<Selection>,
) -> Result<(StatusCode, Json<offline::Run>), AppError> {
    Ok((StatusCode::ACCEPTED, Json(offline::start(&app, selection)?)))
}

async fn cancel_offline_run(State(app): State<Arc<App>>) -> Result<Json<offline::Run>, AppError> {
    Ok(Json(offline::cancel(&app)?))
}

/// Sends the latest run on connect and again whenever it changes.
async fn stream_offline_run(State(app): State<Arc<App>>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = BroadcastStream::new(app.offline.subscribe()).map(|_| ());
    let runs = stream::once(async {})
        .chain(changes)
        .map(move |()| Ok(Event::default().event("run").data(json!(app.offline.run()).to_string())));
    Sse::new(runs).keep_alive(KeepAlive::default())
}

#[derive(Serialize)]
struct OfflineArticle {
    #[serde(flatten)]
    article: ArticleSummary,
    original: Option<String>,
    translation: Option<String>,
    summary: Option<String>,
}

/// The selected articles with their texts, for the client to save as an offline copy.
async fn offline_bundle(State(app): State<Arc<App>>, Json(selection): Json<Selection>) -> Result<Json<Value>, AppError> {
    let articles = summarize(&app, &selection.articles(&app)?)?
        .into_iter()
        .map(|article| {
            let id = article.id;
            Ok(OfflineArticle {
                article,
                original: app.workspace.read(id, Doc::Original)?,
                translation: app.workspace.read(id, Doc::Translation)?,
                summary: app.workspace.read(id, Doc::Summary)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(Json(json!({ "articles": articles })))
}

async fn usage_summary(State(app): State<Arc<App>>) -> Result<Json<usage::Summary>, AppError> {
    Ok(Json(usage::summary(&app.db)?))
}

/// Sends the usage summary on connect and again whenever a claude run is recorded.
async fn stream_usage(State(app): State<Arc<App>>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = BroadcastStream::new(app.usage.subscribe()).map(|_| ());
    let summaries = stream::once(async {}).chain(changes).map(move |()| {
        let event = match usage::summary(&app.db) {
            Ok(summary) => Event::default().event("usage").data(json!(summary).to_string()),
            Err(e) => Event::default().event("error").data(json!({ "message": format!("{e:#}") }).to_string()),
        };
        Ok(event)
    });
    Sse::new(summaries).keep_alive(KeepAlive::default())
}

#[derive(Serialize)]
struct ChatHistory {
    messages: Vec<ChatMessage>,
    running: bool,
}

async fn chat_history(State(app): State<Arc<App>>, Path(id): Path<i64>) -> Result<Json<ChatHistory>, AppError> {
    app.db.get_article(id)?.ok_or(AppError::NotFound)?;
    Ok(Json(ChatHistory { messages: app.db.chat_messages(id)?, running: app.jobs.is_running(id, JobKind::Chat) }))
}

#[derive(Deserialize)]
struct ChatRequest {
    message: String,
}

async fn send_chat(
    State(app): State<Arc<App>>,
    Path(id): Path<i64>,
    Json(request): Json<ChatRequest>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    chat::send(&app, id, &request.message)?;
    Ok((StatusCode::ACCEPTED, Json(json!({}))))
}
