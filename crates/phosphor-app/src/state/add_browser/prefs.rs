//! The browser's two lists of the player's own: the last few things added,
//! and the favourites. Preferences of the machine's — not part of any song,
//! so not undo steps.
//!
//! The recents are kept in `config.json` like the theme, by name rather
//! than by a place in a list: `juno60#12` is the Juno-60 on its thirteenth
//! patch whatever order the browser draws in, and a plugin is kept as
//! `plugin:clap:com.vendor.id`, the way the recent plugins are.
//!
//! The favourites are the one list every instrument shares —
//! [`crate::favourites`] — kept by a name that survives a bank growing. The
//! browser used to keep its own in `config.json` in the recents' spelling;
//! [`legacy_favourites`] reads that list once, for the first run that has
//! no favourites file of its own.

use serde_json::Value;

use crate::favourites::Favourites;
use crate::sound_ref::SoundRef;
use crate::state::InstrumentType;

use super::catalog::Pick;

/// How many recent adds are kept — the four that `1`–`4` add.
pub const RECENT_COUNT: usize = 4;

const RECENT_KEY: &str = "add_recent";
/// Where the browser kept its favourites before they were everyone's.
const FAVOURITES_KEY: &str = "add_favourites";

/// The player's recents and favourites.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    /// Newest first, at most [`RECENT_COUNT`].
    pub recent: Vec<Pick>,
    /// Every instrument's favourites — the browser's star and the
    /// favourites view's list.
    pub favourites: Favourites,
}

/// The browser's old favourites list, carried over to stable names: what a
/// first run with no favourites file starts from. Empty on a run that does
/// not write the player's files, so a test never sees the player's own.
#[must_use]
pub fn legacy_favourites() -> Vec<SoundRef> {
    if !crate::plugins::armed() {
        return Vec::new();
    }
    match crate::config::read(FAVOURITES_KEY) {
        Some(Value::Array(items)) => {
            items.iter().filter_map(Value::as_str).filter_map(parse).filter_map(Pick::sound_ref).collect()
        }
        _ => Vec::new(),
    }
}

impl Prefs {
    /// Read on a run that writes the player's files; empty otherwise, so a
    /// test never sees the player's own lists.
    #[must_use]
    pub fn load() -> Self {
        let mut prefs = if crate::plugins::armed() {
            let recent = match crate::config::read(RECENT_KEY) {
                Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).filter_map(parse).collect(),
                _ => Vec::new(),
            };
            Self { recent, favourites: Favourites::load(Favourites::default_path()) }
        } else {
            Self::default()
        };
        prefs.recent.truncate(RECENT_COUNT);
        if prefs.recent.is_empty() {
            prefs.recent = first_recents();
        }
        prefs
    }

    /// A pick was added: it goes to the front of the recents. A group is a
    /// gesture on the tracks there are, not a sound to come back to, so it
    /// is not kept.
    pub fn remember(&mut self, pick: Pick) {
        if matches!(pick, Pick::Group | Pick::Return) {
            return;
        }
        self.recent.retain(|&p| p != pick);
        self.recent.insert(0, pick);
        self.recent.truncate(RECENT_COUNT);
        save(RECENT_KEY, &self.recent);
    }

    /// Whether `pick` is starred. A patch is asked by its place, which the
    /// list keeps worked out, so a column of patches costs a lookup a row.
    #[must_use]
    pub fn is_favourite(&self, pick: Pick) -> bool {
        match pick {
            Pick::Sound { instrument, patch: Some(patch) } => self.favourites.has_factory(instrument, patch),
            other => other.sound_ref().is_some_and(|sound| self.favourites.contains(&sound)),
        }
    }

    /// Star it, or unstar it. Answers whether it is a favourite now.
    pub fn toggle_favourite(&mut self, pick: Pick) -> bool {
        pick.sound_ref().is_some_and(|sound| self.favourites.toggle(sound))
    }

    /// The favourites the browser can add as they are — instruments,
    /// patches, track kinds — in family order, and in the order they were
    /// starred within a family.
    #[must_use]
    pub fn favourites_in_order(&self) -> Vec<Pick> {
        let mut list: Vec<Pick> =
            self.favourites.list().iter().filter_map(|s| s.resolve()).filter_map(|r| Pick::of(&r)).collect();
        list.sort_by_key(|p| p.family().index());
        list
    }
}

/// What `1`–`3` add before anything has been added: an audio track, the
/// default synth and the kit a Drum Rack opens on — so the first track
/// anyone makes, a voice or a beat, is one key from the browser. Nothing
/// is written down until a real add replaces them.
fn first_recents() -> Vec<Pick> {
    let rack = InstrumentType::DrumRack;
    let kit = crate::factory::index_of(rack, &crate::preset::defaults(rack)).unwrap_or(0);
    vec![Pick::AudioTrack, Pick::instrument(InstrumentType::Synth), Pick::kit(kit)]
}

fn save(key: &str, picks: &[Pick]) {
    if crate::plugins::armed() {
        crate::config::write(key, Value::Array(picks.iter().filter_map(|&p| name(p)).map(Value::from).collect()));
    }
}

/// How a pick is written down. `None` for a plugin this build cannot name.
#[must_use]
pub fn name(pick: Pick) -> Option<String> {
    Some(match pick {
        Pick::AudioTrack => "audio".to_string(),
        Pick::Group => "group".to_string(),
        Pick::Return => "return".to_string(),
        // A plugin's patches are its own: the plugin alone is kept.
        Pick::Sound { instrument: instrument @ InstrumentType::Plugin(_), .. } => crate::sound_ref::synth_key(instrument)?,
        Pick::Sound { instrument, patch } => {
            let key = crate::sound_ref::synth_key(instrument)?;
            match patch {
                Some(patch) => format!("{key}#{patch}"),
                None => key,
            }
        }
    })
}

/// A pick read back from [`name`]. A patch past the end of its bank is
/// dropped, rather than adding a sound that is not there.
#[must_use]
pub fn parse(text: &str) -> Option<Pick> {
    match text {
        "audio" => return Some(Pick::AudioTrack),
        "group" => return Some(Pick::Group),
        "return" => return Some(Pick::Return),
        _ => {}
    }
    // A plugin's id may hold any character, so it is read whole.
    if text.starts_with("plugin:") {
        return Some(Pick::instrument(crate::sound_ref::synth_of(text)?));
    }
    let (key, patch) = match text.split_once('#') {
        Some((key, patch)) => (key, Some(patch.parse::<usize>().ok()?)),
        None => (text, None),
    };
    let instrument = crate::sound_ref::synth_of(key)?;
    if let Some(patch) = patch {
        crate::factory::name(instrument, patch)?;
    }
    Some(Pick::Sound { instrument, patch })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of pick is written down and read back as itself.
    #[test]
    fn picks_round_trip_by_name() {
        for pick in [
            Pick::AudioTrack,
            Pick::Group,
            Pick::instrument(InstrumentType::Juno60),
            Pick::Sound { instrument: InstrumentType::DX7, patch: Some(200) },
            Pick::kit(19),
            Pick::instrument(InstrumentType::Sequencer),
        ] {
            assert_eq!(parse(&name(pick).unwrap()), Some(pick), "{pick:?}");
        }
        assert_eq!(parse("juno60#9999"), None, "a patch past the bank came back");
        assert_eq!(parse("theremin"), None);
    }

    /// Recents: newest first, no repeats, four at most, never a group.
    #[test]
    fn recents_keep_the_last_four() {
        let mut prefs = Prefs::default();
        for i in [InstrumentType::Juno60, InstrumentType::DX7, InstrumentType::Rhodes, InstrumentType::Synth, InstrumentType::Teo5] {
            prefs.remember(Pick::instrument(i));
        }
        prefs.remember(Pick::instrument(InstrumentType::Rhodes));
        prefs.remember(Pick::Group);
        let names: Vec<_> = prefs.recent.iter().map(|p| p.label()).collect();
        assert_eq!(names, ["Rhodes", "TEO-5", "Phosphor Synth", "DX7"]);
    }

    /// With nothing added yet, the recents offer an audio track first, then
    /// the default synth and a kit; the first real add goes in front.
    #[test]
    fn a_first_run_offers_an_audio_track_on_one() {
        let mut prefs = Prefs::load();
        assert_eq!(prefs.recent.first(), Some(&Pick::AudioTrack));
        assert_eq!(prefs.recent.len(), 3);
        prefs.remember(Pick::instrument(InstrumentType::Juno60));
        assert_eq!(prefs.recent[0], Pick::instrument(InstrumentType::Juno60));
        assert_eq!(prefs.recent[1], Pick::AudioTrack);
    }

    /// A star toggles, and favourites list in family order.
    #[test]
    fn favourites_toggle_and_sort_by_family() {
        let mut prefs = Prefs::default();
        assert!(prefs.toggle_favourite(Pick::AudioTrack));
        assert!(prefs.toggle_favourite(Pick::kit(0)));
        assert!(prefs.toggle_favourite(Pick::Sound { instrument: InstrumentType::Juno60, patch: Some(3) }));
        assert_eq!(prefs.favourites_in_order()[0].family(), super::super::catalog::Family::Synths);
        assert!(!prefs.toggle_favourite(Pick::kit(0)));
        assert_eq!(prefs.favourites.len(), 2);
    }
}
