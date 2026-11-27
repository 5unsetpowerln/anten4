use std::path::Path;

use anten4::config::Config;

fn example_path() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../anten4.example.toml"))
}

#[test]
fn example_config_matches_the_config_format() {
    let config = Config::load(example_path()).unwrap();
    assert_eq!(config.feeds.len(), 1);
    assert_eq!(config.source_color("Hacker News"), Some("#ff6600"));
    assert_eq!(config.source_color("Manual"), None);
    assert_eq!(config.claude.chat_model, None);
}

fn example() -> String {
    std::fs::read_to_string(example_path()).unwrap()
}

/// Loads `text` as a configuration file and returns the error message.
fn load_error(text: &str) -> String {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("anten4.toml");
    std::fs::write(&path, text).unwrap();
    format!("{:#}", Config::load(&path).unwrap_err())
}

#[test]
fn feeds_need_a_hex_color_and_a_name_of_their_own() {
    assert!(load_error(&example().replace("color = \"#ff6600\"", "color = \"orange\"")).contains("#RRGGBB"));
    assert!(load_error(&example().replace("name = \"Hacker News\"", "name = \"Manual\"")).contains("reserved"));
    let same_name = "[[feeds]]\nname = \"Hacker News\"\nurl = \"https://example.com/rss\"\ncolor = \"#000000\"\n";
    assert!(load_error(&format!("{}\n{same_name}", example())).contains("two feeds"));
}

#[test]
fn unknown_keys_are_rejected() {
    let with_typo = example().replace("poll_interval_minutes", "poll_interval_minute");
    let error = toml::from_str::<Config>(&with_typo).unwrap_err().to_string();
    assert!(error.contains("poll_interval_minute"), "{error}");
}
