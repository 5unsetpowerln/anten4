use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub listen: SocketAddr,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub poll_interval_minutes: u64,
    /// The Hacker News API (e.g. https://hacker-news.firebaseio.com/v0), used to tell job ads from stories.
    pub hacker_news_api: String,
    pub claude: ClaudeConfig,
    pub feeds: Vec<Feed>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaudeConfig {
    pub bin: PathBuf,
    pub generation_model: String,
    pub chat_model: Option<String>,
    pub max_concurrent_generations: usize,
    pub timeout_minutes: u64,
    /// The yomiyasu skill (the directory holding its SKILL.md) that polishes every translation and summary.
    pub yomiyasu_skill_dir: PathBuf,
}

/// The source of articles added by URL; no feed may use this name.
pub const MANUAL_SOURCE: &str = "Manual";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    /// Shown as the source of its articles.
    pub name: String,
    pub url: String,
    /// The color of the source's mark, as #RRGGBB.
    pub color: String,
}

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let config: Self = toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        config.validate().with_context(|| format!("checking {}", path.display()))?;
        Ok(config)
    }

    fn validate(&self) -> anyhow::Result<()> {
        for (i, feed) in self.feeds.iter().enumerate() {
            if feed.name == MANUAL_SOURCE {
                bail!("the feed name {MANUAL_SOURCE:?} is reserved for articles added by URL");
            }
            if self.feeds[..i].iter().any(|other| other.name == feed.name) {
                bail!("two feeds are named {:?}; sources are told apart by name", feed.name);
            }
            let hex = feed.color.strip_prefix('#').unwrap_or_default();
            if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                bail!("feed {:?}: color must look like #RRGGBB, not {:?}", feed.name, feed.color);
            }
        }
        Ok(())
    }

    /// The color of a configured feed; None for articles added by URL and for feeds no longer configured.
    pub fn source_color(&self, source: &str) -> Option<&str> {
        self.feeds.iter().find(|feed| feed.name == source).map(|feed| feed.color.as_str())
    }

    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.poll_interval_minutes * 60)
    }
}

impl ClaudeConfig {
    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_minutes * 60)
    }
}
