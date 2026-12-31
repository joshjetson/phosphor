//! The effects browser's two lists of the player's own: the last few
//! things added, and the favourites. Preferences of the machine's, kept in
//! `config.json` by name — `reverb`, `midi:arp`, `process:auto-chop` — so
//! they survive the catalogue growing. Not part of any song, so not undo
//! steps.

use serde_json::Value;

use super::catalog::Entry;

/// How many recent adds are kept — the four that `1`–`4` add, as in the add
/// browser.
pub const RECENT_COUNT: usize = 4;

const RECENT_KEY: &str = "fx_recent";
const FAVOURITES_KEY: &str = "fx_favourites";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FxPrefs {
    /// Newest first, at most [`RECENT_COUNT`].
    pub recent: Vec<Entry>,
    /// In the order they were starred.
    pub favourites: Vec<Entry>,
}

fn read(key: &str) -> Vec<Entry> {
    match crate::config::read(key) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).filter_map(Entry::from_key).collect(),
        _ => Vec::new(),
    }
}

fn save(key: &str, entries: &[Entry]) {
    if crate::plugins::armed() {
        crate::config::write(key, Value::Array(entries.iter().map(|e| Value::from(e.key())).collect()));
    }
}

impl FxPrefs {
    /// Read on a run that writes the player's files; empty otherwise, so a
    /// test never sees the player's own lists.
    #[must_use]
    pub fn load() -> Self {
        if !crate::plugins::armed() {
            return Self::default();
        }
        let mut recent = read(RECENT_KEY);
        recent.truncate(RECENT_COUNT);
        Self { recent, favourites: read(FAVOURITES_KEY) }
    }

    /// `entry` was added: to the front of the recents. The plugins row is
    /// a list, not a thing added.
    pub fn remember(&mut self, entry: Entry) {
        if entry == Entry::Plugins {
            return;
        }
        self.recent.retain(|&e| e != entry);
        self.recent.insert(0, entry);
        self.recent.truncate(RECENT_COUNT);
        save(RECENT_KEY, &self.recent);
    }

    #[must_use]
    pub fn is_favourite(&self, entry: Entry) -> bool {
        self.favourites.contains(&entry)
    }

    /// Star it, or unstar it. Answers whether it is a favourite now.
    pub fn toggle_favourite(&mut self, entry: Entry) -> bool {
        if entry == Entry::Plugins {
            return false;
        }
        let starred = if self.is_favourite(entry) {
            self.favourites.retain(|&e| e != entry);
            false
        } else {
            self.favourites.push(entry);
            true
        };
        save(FAVOURITES_KEY, &self.favourites);
        starred
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{FxType, MidiFxType};

    #[test]
    fn recents_keep_the_last_four_newest_first() {
        let mut prefs = FxPrefs::default();
        for fx in [FxType::Eq, FxType::Reverb, FxType::Delay, FxType::Tape, FxType::Gate] {
            prefs.remember(Entry::Fx(fx));
        }
        prefs.remember(Entry::Fx(FxType::Delay));
        prefs.remember(Entry::Plugins);
        let names: Vec<String> = prefs.recent.iter().map(|e| e.label()).collect();
        assert_eq!(names, ["delay", "gate", "tape", "reverb"]);
    }

    #[test]
    fn a_star_toggles_and_the_plugins_row_takes_none() {
        let mut prefs = FxPrefs::default();
        assert!(prefs.toggle_favourite(Entry::Midi(MidiFxType::Arp)));
        assert!(prefs.is_favourite(Entry::Midi(MidiFxType::Arp)));
        assert!(!prefs.toggle_favourite(Entry::Midi(MidiFxType::Arp)));
        assert!(!prefs.toggle_favourite(Entry::Plugins));
        assert!(prefs.favourites.is_empty());
    }

    /// A test run never reads the player's lists.
    #[test]
    fn a_test_run_starts_empty() {
        assert_eq!(FxPrefs::load(), FxPrefs::default());
    }
}
