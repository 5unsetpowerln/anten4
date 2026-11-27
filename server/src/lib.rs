pub mod api;
pub mod chat;
pub mod claude;
pub mod collect;
pub mod config;
pub mod db;
pub mod error;
pub mod extract;
pub mod generate;
pub mod jobs;
pub mod offline;
pub mod usage;
pub mod workspace;
pub mod yomiyasu;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use tokio::sync::Semaphore;

use config::Config;
use db::Db;
use jobs::Jobs;
use usage::Usage;
use workspace::Workspace;

const MAX_CONCURRENT_EXTRACTIONS: usize = 4;

pub struct App {
    pub config: Config,
    pub db: Db,
    pub workspace: Workspace,
    pub http: reqwest::Client,
    pub extract_slots: Semaphore,
    pub generation_slots: Semaphore,
    pub jobs: Jobs,
    pub usage: Usage,
    pub offline: offline::Offline,
}

impl App {
    pub fn new(config: Config) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(&config.data_dir)
            .with_context(|| format!("creating {}", config.data_dir.display()))?;
        let db = Db::open(&config.data_dir.join("anten4.db"))?;
        let workspace = Workspace::new(config.data_dir.join("articles"));
        let http = reqwest::Client::builder()
            .user_agent(concat!("anten4/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .build()?;
        let generation_slots = Semaphore::new(config.claude.max_concurrent_generations);
        Ok(Arc::new(Self {
            config,
            db,
            workspace,
            http,
            extract_slots: Semaphore::new(MAX_CONCURRENT_EXTRACTIONS),
            generation_slots,
            jobs: Jobs::default(),
            usage: Usage::default(),
            offline: offline::Offline::default(),
        }))
    }
}
