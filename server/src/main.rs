use std::path::PathBuf;

use anyhow::Context;
use anten4::config::Config;
use anten4::{App, api, collect};
use tracing::{error, info};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let config_path: PathBuf = std::env::args_os().nth(1).context("usage: anten4 <config.toml>")?.into();
    let app = App::new(Config::load(&config_path)?)?;

    let listener = tokio::net::TcpListener::bind(app.config.listen)
        .await
        .with_context(|| format!("binding {}", app.config.listen))?;
    info!("listening on http://{}", listener.local_addr()?);

    let collector = app.clone();
    tokio::spawn(async move {
        if let Err(e) = collect::resume_pending(&collector).await {
            error!(error = format!("{e:#}"), "failed to resume pending extractions");
        }
        let interval = collector.config.poll_interval();
        loop {
            collect::collect_once(&collector).await;
            tokio::time::sleep(interval).await;
        }
    });

    axum::serve(listener, api::router(app)).await?;
    Ok(())
}
