//! What the add browser offers: the families down its left side, the things
//! each one holds, and the factory sounds behind every instrument.
//!
//! Counts and names are the instruments' own, read from `phosphor-dsp` and
//! [`crate::factory`] rather than written down here, so a bank that grows
//! grows the browser with it.

use crate::plugins::{self, PluginId};
use crate::sound_ref::{Resolved, SoundRef, TrackKind};
use crate::state::InstrumentType;

/// A family on the browser's left. In the order they sit down the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Family {
    Recent,
    Favourites,
    #[default]
    Synths,
    Drums,
    Samplers,
    Plugins,
    Tracks,
}

impl Family {
    pub const ALL: [Family; 7] = [
        Self::Recent,
        Self::Favourites,
        Self::Synths,
        Self::Drums,
        Self::Samplers,
        Self::Plugins,
        Self::Tracks,
    ];

    /// What the browser calls it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent",
            Self::Favourites => "Favourites",
            Self::Synths => "Synths",
            Self::Drums => "Drums",
            Self::Samplers => "Samplers",
            Self::Plugins => "Plugins",
            Self::Tracks => "Tracks",
        }
    }

    /// Its place in [`Family::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&f| f == self).unwrap_or(0)
    }
}

/// One thing the browser adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// An instrument track playing `instrument` — a built-in, the step
    /// sequencer or a plugin — on its factory sound at `patch` (its place in
    /// the bank, as [`crate::factory::index_of`] reads it), or on the first
    /// one when `patch` is `None`. A drum kit is the Drum Rack on that kit.
    Sound { instrument: InstrumentType, patch: Option<usize> },
    /// An audio track: a voice, a guitar, a mic.
    AudioTrack,
    /// A group around the selected tracks, as `g` makes one.
    Group,
    /// A return: a strip every track can send some of its sound to — a
    /// reverb, a delay — as `a` on a return's row adds one.
    Return,
}

impl Pick {
    /// An instrument on its first sound.
    #[must_use]
    pub const fn instrument(instrument: InstrumentType) -> Self {
        Self::Sound { instrument, patch: None }
    }

    /// The Drum Rack on the kit in slot `slot`.
    #[must_use]
    pub const fn kit(slot: usize) -> Self {
        Self::Sound { instrument: InstrumentType::DrumRack, patch: Some(slot) }
    }

    /// The family it is filed under.
    #[must_use]
    pub fn family(self) -> Family {
        match self {
            Self::AudioTrack | Self::Group | Self::Return => Family::Tracks,
            Self::Sound { instrument, .. } => match instrument {
                InstrumentType::DrumRack => Family::Drums,
                InstrumentType::Sampler => Family::Samplers,
                InstrumentType::Sequencer | InstrumentType::External => Family::Tracks,
                InstrumentType::Plugin(_) => Family::Plugins,
                _ => Family::Synths,
            },
        }
    }

    /// The instrument it builds, when it builds one.
    #[must_use]
    pub fn instrument_type(self) -> Option<InstrumentType> {
        match self {
            Self::Sound { instrument, .. } => Some(instrument),
            _ => None,
        }
    }

    /// The plugin it loads, when it is one.
    #[must_use]
    pub fn plugin(self) -> Option<PluginId> {
        self.instrument_type().and_then(InstrumentType::plugin)
    }

    /// Whether this is one sound of an instrument rather than the
    /// instrument itself — a patch, or a kit.
    #[must_use]
    pub fn is_patch(self) -> bool {
        matches!(self, Self::Sound { patch: Some(_), .. })
    }

    /// Its name on a row: the instrument's, a kit's, or `name · patch`.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::AudioTrack => "Audio track".to_string(),
            Self::Group => "Group".to_string(),
            Self::Return => "Return track".to_string(),
            Self::Sound { instrument: InstrumentType::DrumRack, patch: Some(slot) } => kit_name(slot).to_string(),
            Self::Sound { instrument, patch: Some(patch) } => {
                format!("{} \u{b7} {}", instrument.label(), tidy(patch_name(instrument, patch).unwrap_or("?")))
            }
            Self::Sound { instrument: InstrumentType::Sequencer, .. } => "Step sequencer".to_string(),
            Self::Sound { instrument: InstrumentType::External, .. } => "External synth (MIDI out)".to_string(),
            Self::Sound { instrument, .. } => instrument.label().into_owned(),
        }
    }

    /// Whether it can be added now: a plugin that is no longer installed
    /// cannot, and is drawn red where a recent or a favourite names it.
    #[must_use]
    pub fn is_available(self) -> bool {
        self.plugin().is_none_or(plugins::is_installed)
    }

    /// The name a favourite keeps it by. `None` for a plugin this run
    /// cannot name.
    #[must_use]
    pub fn sound_ref(self) -> Option<SoundRef> {
        Some(match self {
            Self::AudioTrack => SoundRef::Track { track: TrackKind::Audio },
            Self::Group => SoundRef::Track { track: TrackKind::Group },
            Self::Return => SoundRef::Track { track: TrackKind::Return },
            Self::Sound { instrument, patch: Some(patch) } => SoundRef::factory(instrument, patch)?,
            Self::Sound { instrument, patch: None } => SoundRef::instrument(instrument)?,
        })
    }

    /// The pick a favourite adds, where the browser adds it as it is: a
    /// preset or a kit of the player's is a row of its own.
    #[must_use]
    pub fn of(resolved: &Resolved) -> Option<Self> {
        Some(match *resolved {
            Resolved::Instrument(instrument) => Self::instrument(instrument),
            Resolved::Factory(instrument, patch) => Self::Sound { instrument, patch: Some(patch) },
            Resolved::Track(TrackKind::Audio) => Self::AudioTrack,
            Resolved::Track(TrackKind::Group) => Self::Group,
            Resolved::Track(TrackKind::Return) => Self::Return,
            // An effect's sound goes on an effect, not a track of its own;
            // a Dream patch is a row of the list's own.
            Resolved::Preset(..)
            | Resolved::Kit(_)
            | Resolved::EffectFactory(..)
            | Resolved::EffectPreset(..)
            | Resolved::Dream(_) => return None,
        })
    }
}

/// The synths, grouped by how they sound rather than by who made them.
/// Phosphor's own synth leads: it is the all-rounder, and the instrument
/// the add menu has always opened on.
pub const SYNTH_GROUPS: &[(&str, &[InstrumentType])] = &[
    ("phosphor", &[InstrumentType::Synth, InstrumentType::Wavetable]),
    (
        "analog poly",
        &[
            InstrumentType::Juno60,
            InstrumentType::Juno106,
            InstrumentType::Jupiter8,
            InstrumentType::Prophet6,
            InstrumentType::Teo5,
            InstrumentType::Cs80,
        ],
    ),
    ("mono \u{b7} duo", &[InstrumentType::Odyssey, InstrumentType::LittlePhatty]),
    ("fm \u{b7} keys", &[InstrumentType::DX7, InstrumentType::Rhodes, InstrumentType::B3]),
    // Last rather than first: Enter on a fresh browser has always added
    // the Phosphor synth, and a hand that knows that keeps working.
    ("your own", &[InstrumentType::Dream]),
];

/// The group a synth is filed under, for the heading over it.
#[must_use]
pub fn synth_group(instrument: InstrumentType) -> Option<&'static str> {
    SYNTH_GROUPS.iter().find(|(_, members)| members.contains(&instrument)).map(|(name, _)| *name)
}

/// Every synth, in browser order.
pub fn synths() -> impl Iterator<Item = InstrumentType> {
    SYNTH_GROUPS.iter().flat_map(|(_, members)| members.iter().copied())
}

/// The things a family holds when nothing is typed, recents and favourites
/// aside — those are the player's, see [`super::prefs`].
#[must_use]
pub fn family_picks(family: Family) -> Vec<Pick> {
    match family {
        Family::Synths => synths().map(Pick::instrument).collect(),
        Family::Drums => phosphor_dsp::drum_rack::knob_kits().map(Pick::kit).collect(),
        Family::Samplers => vec![Pick::instrument(InstrumentType::Sampler)],
        Family::Tracks => vec![
            Pick::AudioTrack,
            Pick::instrument(InstrumentType::Sequencer),
            Pick::instrument(InstrumentType::External),
            Pick::Group,
            Pick::Return,
        ],
        Family::Recent | Family::Favourites | Family::Plugins => Vec::new(),
    }
}

/// How many factory sounds an instrument carries — constant time, from the
/// banks' own sizes.
#[must_use]
pub fn patch_count(instrument: InstrumentType) -> usize {
    use phosphor_dsp::{drum_rack, dx7, juno, jupiter, odyssey, phatty, prophet6, rhodes, synth, teo5};
    match instrument {
        InstrumentType::Synth => synth::PATCH_COUNT,
        InstrumentType::Jupiter8 => jupiter::PATCH_COUNT,
        InstrumentType::Juno60 => juno::PATCH_COUNT,
        InstrumentType::Juno106 => juno::j106::PATCH_COUNT,
        InstrumentType::Odyssey => odyssey::PATCH_COUNT,
        InstrumentType::Rhodes => rhodes::PATCH_COUNT,
        InstrumentType::LittlePhatty => phatty::PATCH_COUNT,
        InstrumentType::B3 => phosphor_dsp::organ::PATCH_COUNT,
        InstrumentType::Cs80 => phosphor_dsp::cs80::PATCH_COUNT,
        InstrumentType::Wavetable => phosphor_dsp::wavetable::bank::PATCH_COUNT,
        InstrumentType::Prophet6 => prophet6::PROGRAM_COUNT,
        InstrumentType::Teo5 => teo5::PROGRAM_COUNT,
        InstrumentType::DX7 => dx7::VOICE_COUNT,
        InstrumentType::DrumRack => drum_rack::knob_kits().count(),
        InstrumentType::Sampler
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => 0,
    }
}

/// The places of an instrument's factory sounds in its bank, in order:
/// every place but a retired drum kit's.
pub fn patches(instrument: InstrumentType) -> Box<dyn Iterator<Item = usize>> {
    match instrument {
        InstrumentType::DrumRack => Box::new(phosphor_dsp::drum_rack::knob_kits()),
        other => Box::new(0..patch_count(other)),
    }
}

/// The sound an instrument row adds on: its first factory sound — `None`
/// for one with no factory set (the sampler, the sequencer, a plugin).
#[must_use]
pub fn first_patch(instrument: InstrumentType) -> Option<usize> {
    patches(instrument).next()
}

/// The factory sound at `patch` as the panel names it, trimmed.
#[must_use]
pub fn patch_name(instrument: InstrumentType, patch: usize) -> Option<&'static str> {
    crate::factory::name(instrument, patch).map(str::trim)
}

/// A name with its runs of spaces closed up: the DX7 pads its names to ten
/// characters, `PIANO   1`, which reads as two names in a list.
#[must_use]
pub fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A drum kit's name on the browser: the long name where the kit has one,
/// else the knob's label.
#[must_use]
pub fn kit_name(slot: usize) -> &'static str {
    match phosphor_dsp::drum_rack::KIT_LABELS.get(slot).copied().unwrap_or("?") {
        "linn" => "LinnDrum",
        "dmx" => "DMX",
        "sds-v" => "SDS-V",
        "cr-78" => "CR-78",
        "basement" => "Basement Twelve",
        "platinum" => "Platinum Era",
        "backline" => "Platinum Backline",
        "lofi" => "Lo-Fi",
        label => label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every built-in instrument is somewhere in the browser, once.
    #[test]
    fn every_instrument_has_one_place() {
        let everywhere: Vec<Pick> = Family::ALL.iter().flat_map(|&f| family_picks(f)).collect();
        for &instrument in InstrumentType::ALL {
            let found = everywhere
                .iter()
                .filter(|p| p.instrument_type() == Some(instrument) && !p.is_patch())
                .count();
            let expected = usize::from(instrument != InstrumentType::DrumRack);
            assert_eq!(found, expected, "{instrument:?}");
        }
        for pick in &everywhere {
            assert!(family_picks(pick.family()).contains(pick), "{pick:?} filed in the wrong family");
        }
    }

    /// The counts are the banks', and the kits are the knob's.
    #[test]
    fn counts_are_the_banks() {
        assert_eq!(patch_count(InstrumentType::Juno60), 56);
        assert_eq!(patch_count(InstrumentType::Prophet6), 1000);
        assert_eq!(patch_count(InstrumentType::DrumRack), family_picks(Family::Drums).len());
        assert_eq!(patches(InstrumentType::DrumRack).count(), 19);
        for &instrument in InstrumentType::ALL {
            for patch in patches(instrument) {
                assert!(patch_name(instrument, patch).is_some(), "{instrument:?} {patch}");
            }
        }
        assert_eq!(kit_name(19), "Platinum Era");
        assert_eq!(Pick::kit(19).label(), "Platinum Era");
    }
}
