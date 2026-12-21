//! The player's own folder is never written by a test.
//!
//! Every preference goes through `phosphor_app::paths::app_dir`, and a test
//! build answers a scratch folder there (the `test-home` feature this crate
//! turns on for its tests). This walks the things that save preferences and
//! checks the player's `config.json` afterwards, byte for byte and by its
//! modified time.

use phosphor_app::paths::{self, OVERRIDE_VAR};
use phosphor_app::state::add_browser::catalog::Pick;
use phosphor_app::state::add_browser::prefs::Prefs;
use serde_json::Value;

/// The player's `config.json`: where the environment points, the override
/// left out — another test may set it for a moment to a scratch folder of
/// its own.
fn players_config() -> Option<std::path::PathBuf> {
    let env = |key: &str| (key != OVERRIDE_VAR).then(|| std::env::var(key).ok()).flatten();
    paths::app_dir_in(paths::NATIVE, env).map(|dir| dir.join("config.json"))
}

/// Its bytes and modified time, or `None` when there is no such file.
fn snapshot(path: &std::path::Path) -> Option<(Vec<u8>, std::time::SystemTime)> {
    let bytes = std::fs::read(path).ok()?;
    Some((bytes, std::fs::metadata(path).ok()?.modified().ok()?))
}

#[test]
fn saving_preferences_never_touches_the_players_config() {
    let Some(real) = players_config() else { return };
    let before = snapshot(&real);

    // The preferences land in a scratch folder — the test run's own, or
    // another test's for a moment — and never the player's.
    let written = phosphor_app::config::config_file().expect("a test build always has a folder");
    assert_ne!(written, real, "preferences would be written to the player's config.json");

    // A theme walk saves each theme as it goes.
    for index in 0..crate::theme::THEME_COUNT {
        crate::theme::set_theme(index);
    }
    crate::theme::set_theme(0);

    // An add-browser pick and a recent plugin record. On a run that is not
    // the real launch neither writes at all; their keys are also written
    // straight through the one path they would use, so the guard that
    // matters here is the folder, not that switch.
    let mut prefs = Prefs::load();
    prefs.remember(Pick::AudioTrack);
    phosphor_app::plugins::recent::save(&[]);
    phosphor_app::config::write("add_recent", Value::Array(vec![Value::from("audio")]));
    phosphor_app::config::write("recent_plugins", Value::Array(Vec::new()));

    assert_eq!(snapshot(&real), before, "the player's config.json changed under a test");
}
