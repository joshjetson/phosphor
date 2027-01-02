//! What the effects browser offers: its sections down the left, and every
//! entry in one fixed order behind them.
//!
//! The order is the old flat menu's — the built-in effects, the MIDI
//! effects, then the processes, then the way into the plugins — and an
//! entry's place in it is what the browser's cursor holds. A section is a
//! view onto that list, so moving between sections never changes what an
//! entry is, and the place a hand learned for `eq` is the place it has.

use crate::state::{FxType, MidiFxType};

/// A job run once on a clip or a recording — not an insert that stays on
/// the strip. They live in the browser beside the effects because that is
/// where a player looks for something to do to a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Process {
    /// Cut a recording onto keys or pads: the chop screen, opened on the
    /// clip at hand. See [`crate::sampler::chop`].
    AutoChop,
}

impl Process {
    pub const ALL: [Process; 1] = [Process::AutoChop];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::AutoChop => "auto chop",
        }
    }

    /// The stable name the player's lists keep it under.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::AutoChop => "auto-chop",
        }
    }
}

/// One row the browser can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Fx(FxType),
    Midi(MidiFxType),
    Process(Process),
    /// The installed effect plugins, a list of their own.
    Plugins,
}

/// How many entries there are: every built-in effect, every MIDI effect,
/// every process and the plugins.
pub const ENTRY_COUNT: usize = FxType::ALL.len() + MidiFxType::ALL.len() + Process::ALL.len() + 1;

/// The entry at `index` of the one order.
#[must_use]
pub fn entry_at(index: usize) -> Option<Entry> {
    let fx = FxType::ALL.len();
    let midi = fx + MidiFxType::ALL.len();
    let process = midi + Process::ALL.len();
    Some(match index {
        i if i < fx => Entry::Fx(FxType::ALL[i]),
        i if i < midi => Entry::Midi(MidiFxType::ALL[i - fx]),
        i if i < process => Entry::Process(Process::ALL[i - midi]),
        i if i == process => Entry::Plugins,
        _ => return None,
    })
}

/// Where `entry` stands in the one order. A plugin of its own is not an
/// entry: it is a row of the plugins' list.
#[must_use]
pub fn index_of(entry: Entry) -> usize {
    (0..ENTRY_COUNT).find(|&i| entry_at(i) == Some(entry)).unwrap_or(0)
}

/// A section down the browser's left, in the order they sit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    Recent,
    Favourites,
    #[default]
    EqFilter,
    Dynamics,
    Drive,
    Space,
    Pitch,
    Midi,
    Processing,
    Plugins,
}

impl Section {
    pub const ALL: [Section; 10] = [
        Self::Recent,
        Self::Favourites,
        Self::EqFilter,
        Self::Dynamics,
        Self::Drive,
        Self::Space,
        Self::Pitch,
        Self::Midi,
        Self::Processing,
        Self::Plugins,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Favourites => "Favourites",
            Self::EqFilter => "EQ & filter",
            Self::Dynamics => "Dynamics",
            Self::Drive => "Drive & colour",
            Self::Space => "Space & time",
            Self::Pitch => "Pitch & voice",
            Self::Midi => "MIDI effects",
            Self::Processing => "Audio processing",
            Self::Plugins => "Plugins",
        }
    }

    /// The name on a column twelve wide.
    #[must_use]
    pub fn short(self) -> &'static str {
        match self {
            Self::Favourites => "Faves",
            Self::EqFilter => "EQ/filter",
            Self::Drive => "Drive",
            Self::Space => "Space",
            Self::Pitch => "Pitch",
            Self::Midi => "MIDI",
            Self::Processing => "Processing",
            other => other.label(),
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    /// Whether the player's own lists fill it rather than the catalogue.
    #[must_use]
    pub fn is_own(self) -> bool {
        matches!(self, Self::Recent | Self::Favourites)
    }
}

/// The catalogue section an entry lives in.
#[must_use]
pub fn section_of(entry: Entry) -> Section {
    match entry {
        Entry::Fx(fx) => match fx {
            FxType::Eq | FxType::Filter => Section::EqFilter,
            FxType::Compressor | FxType::Gate | FxType::Limiter | FxType::Utility => Section::Dynamics,
            FxType::Saturator | FxType::Tape | FxType::VintageSampler => Section::Drive,
            FxType::Delay | FxType::Reverb | FxType::TimeProcessor => Section::Space,
            FxType::PitchShifter | FxType::Vocoder | FxType::Tune => Section::Pitch,
            FxType::Plugin(_) => Section::Plugins,
        },
        Entry::Midi(_) => Section::Midi,
        Entry::Process(_) => Section::Processing,
        Entry::Plugins => Section::Plugins,
    }
}

/// A catalogue section's entries, in the one order.
#[must_use]
pub fn section_entries(section: Section) -> Vec<Entry> {
    (0..ENTRY_COUNT).filter_map(entry_at).filter(|&e| section_of(e) == section && !section.is_own()).collect()
}

impl Entry {
    /// What its row calls it. A MIDI effect says so, for the recents and
    /// the favourites, where it stands among the audio ones.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Fx(fx) => fx.label().into_owned(),
            Self::Midi(midi) => midi.menu_label().to_string(),
            Self::Process(process) => process.label().to_string(),
            Self::Plugins => "plugins".to_string(),
        }
    }

    /// A few words of what it does, for its row and the card.
    #[must_use]
    pub fn line(self) -> &'static str {
        match self {
            Self::Fx(fx) => match fx {
                FxType::Eq => "shape the tone, cut mud, add air",
                FxType::Filter => "sweep the lows or the highs away",
                FxType::Compressor => "evens out the loud and the soft",
                FxType::Gate => "silence between the hits",
                FxType::Limiter => "a ceiling nothing passes",
                FxType::Utility => "gain, pan, width, phase",
                FxType::Saturator => "warmth to grit",
                FxType::Tape => "wow, flutter, a soft top end",
                FxType::VintageSampler => "the 12-bit sampler sound",
                FxType::Delay => "echoes in time with the song",
                FxType::Reverb => "puts it in a room",
                FxType::TimeProcessor => "BBD chorus, flanger, doubler",
                FxType::PitchShifter => "moves the pitch, keeps the time",
                FxType::Vocoder => "makes a synth talk",
                FxType::Tune => "pitch correction that follows your song",
                FxType::Plugin(_) => "a plugin",
            },
            Self::Midi(midi) => match midi {
                MidiFxType::Chord => "one key plays a chord",
                MidiFxType::Chordulator => "fits what you play to the chords",
                MidiFxType::Tonnetz => "walks chords on a grid",
                MidiFxType::Arp => "plays held notes one by one",
                MidiFxType::Wingman => "shows another track's keys",
            },
            Self::Process(Process::AutoChop) => "cuts a recording onto keys or pads",
            Self::Plugins => "the effect plugins you have installed",
        }
    }

    /// A sentence of character for the card.
    #[must_use]
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Fx(FxType::TimeProcessor) => {
                "A bucket-brigade time box: chorus, flanging and doubling from one line of delay."
            }
            Self::Fx(FxType::VintageSampler) => {
                "The grain of an old sampler: fewer bits, a lower rate and the filters they came with."
            }
            Self::Fx(FxType::Tune) => {
                "Pitch correction for a voice or a lead line: it snaps to your chord track or key, \
                 gently or hard, and shows the voice's pitch against the notes."
            }
            Self::Midi(_) => "A MIDI effect: it works on the notes before the instrument plays them.",
            Self::Process(Process::AutoChop) => {
                "Not an insert: it runs once. It finds the hits — or the chord changes — in a \
                 recording, a clip, or notes played through their instrument, and lays the slices \
                 across a sampler's keys, with a clip that plays them back in time."
            }
            Self::Plugins => "Every effect plugin the scan found, recent first, letters to narrow.",
            _ => "An insert: it stays on the strip and works on everything that passes through.",
        }
    }

    /// The stable name the player's lists keep it under.
    #[must_use]
    pub fn key(self) -> String {
        match self {
            Self::Fx(fx) => fx.key().into_owned(),
            Self::Midi(midi) => format!("midi:{}", midi.key()),
            Self::Process(process) => format!("process:{}", process.key()),
            Self::Plugins => "plugins".to_string(),
        }
    }

    /// The entry kept under `key`.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        (0..ENTRY_COUNT).filter_map(entry_at).find(|e| e.key() == key && *e != Self::Plugins)
    }

    /// Whether `wanted` (lower case) finds it: by name, by its words, by
    /// its section — `space` finds the reverb.
    #[must_use]
    pub fn matches(self, wanted: &str) -> bool {
        let find = |text: &str| crate::state::add_browser::filter::find(text, wanted).is_some();
        find(&self.label()) || find(self.line()) || find(section_of(self).label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one order is the old menu's: an effect's place there is its
    /// place here, and the plugins are last.
    #[test]
    fn the_order_keeps_the_old_menus_places() {
        for (i, &fx) in FxType::ALL.iter().enumerate() {
            assert_eq!(entry_at(i), Some(Entry::Fx(fx)));
        }
        for (i, &midi) in MidiFxType::ALL.iter().enumerate() {
            assert_eq!(entry_at(FxType::ALL.len() + i), Some(Entry::Midi(midi)));
        }
        assert_eq!(entry_at(ENTRY_COUNT - 1), Some(Entry::Plugins));
        assert_eq!(entry_at(ENTRY_COUNT), None);
        for i in 0..ENTRY_COUNT {
            assert_eq!(index_of(entry_at(i).unwrap()), i);
        }
    }

    /// Every entry lives in exactly one catalogue section, and the player's
    /// own sections hold nothing of the catalogue's.
    #[test]
    fn every_entry_is_in_one_section() {
        let mut seen = 0;
        for section in Section::ALL {
            let entries = section_entries(section);
            assert_eq!(entries.is_empty(), section.is_own(), "{section:?}");
            seen += entries.len();
        }
        assert_eq!(seen, ENTRY_COUNT);
        assert_eq!(section_of(Entry::Process(Process::AutoChop)), Section::Processing);
    }

    #[test]
    fn entries_round_trip_by_key_and_the_plugins_row_is_not_kept() {
        for i in 0..ENTRY_COUNT - 1 {
            let entry = entry_at(i).unwrap();
            assert_eq!(Entry::from_key(&entry.key()), Some(entry), "{entry:?}");
        }
        assert_eq!(Entry::from_key("plugins"), None);
        assert_eq!(Entry::from_key("theremin"), None);
    }

    #[test]
    fn a_search_finds_by_name_words_and_section() {
        assert!(Entry::Fx(FxType::Reverb).matches("rev"));
        assert!(Entry::Fx(FxType::Reverb).matches("room"));
        assert!(Entry::Fx(FxType::Reverb).matches("space"));
        assert!(Entry::Process(Process::AutoChop).matches("chop"));
        assert!(!Entry::Fx(FxType::Eq).matches("chop"));
    }
}
