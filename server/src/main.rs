use std::path::PathBuf;

use anyhow::Context;
use anten4::config::Config;
use anten4::{App, collect};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let config_path: PathBuf = std::env::args_os().nth(1).context("usage: anten4 <config.toml>")?.into();
    let app = App::new(Config::load(&config_path)?)?;

    collect::resume_pending(&app).await?;
    let interval = app.config.poll_interval();
    loop {
        collect::collect_once(&app).await;
        tokio::time::sleep(interval).await;
    }
}
