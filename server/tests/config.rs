use std::path::Path;

use anten4::config::Config;

fn example_path() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../anten4.example.toml"))
}

#[test]
fn example_config_matches_the_config_format() {
    let config = Config::load(example_path()).unwrap();
    assert_eq!(config.feeds.len(), 1);
    assert_eq!(config.claude.chat_model, None);
}

#[test]
fn unknown_keys_are_rejected() {
    let text = std::fs::read_to_string(example_path()).unwrap();
    let with_typo = text.replace("poll_interval_minutes", "poll_interval_minute");
    let error = toml::from_str::<Config>(&with_typo).unwrap_err().to_string();
    assert!(error.contains("poll_interval_minute"), "{error}");
}
