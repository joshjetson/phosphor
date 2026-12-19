//! What a kit calls its sounds and its panel strips.
//!
//! The panel and the General MIDI note map are the drum machines' names:
//! `bd`, `sd`, `lt`, note 36. The produced kits lay their sounds out by
//! family instead — Platinum Era's kicks run up from A0, its snares after
//! them — and name every sound, so on those kits a strip is the family it
//! mixes and a key is the family's sound it plays: `kick`, `snare 12`.

use super::racks::{backline, kit_basement, lofi, platinum, stage};
use super::{DrumKit, Instrument};
use super::{
    P_BD_ATTACK, P_BD_DECAY, P_BD_LEVEL, P_BD_TONE, P_BD_TUNE, P_CB_LEVEL, P_CH_DECAY, P_CH_LEVEL, P_CP_LEVEL,
    P_CY_DECAY, P_CY_LEVEL, P_CY_TONE, P_CY_TUNE, P_HT_DECAY, P_HT_LEVEL, P_HT_TUNE, P_LT_DECAY, P_LT_LEVEL,
    P_LT_TUNE, P_MT_DECAY, P_MT_LEVEL, P_MT_TUNE, P_OH_DECAY, P_OH_LEVEL, P_RD_LEVEL, P_RD_TUNE, P_RS_LEVEL,
    P_SD_LEVEL, P_SD_SNAPPY, P_SD_TONE, P_SD_TUNE,
};

/// The strip a panel control belongs to, or `None` for the rack's own
/// controls (kit, accent, drive, gain).
fn strip_of_param(index: usize) -> Option<Instrument> {
    Some(match index {
        P_BD_LEVEL | P_BD_TUNE | P_BD_TONE | P_BD_ATTACK | P_BD_DECAY => Instrument::Bd,
        P_SD_LEVEL | P_SD_TUNE | P_SD_TONE | P_SD_SNAPPY => Instrument::Sd,
        P_LT_LEVEL | P_LT_TUNE | P_LT_DECAY => Instrument::LowTom,
        P_MT_LEVEL | P_MT_TUNE | P_MT_DECAY => Instrument::MidTom,
        P_HT_LEVEL | P_HT_TUNE | P_HT_DECAY => Instrument::HighTom,
        P_RS_LEVEL => Instrument::Rim,
        P_CP_LEVEL => Instrument::Clap,
        P_CB_LEVEL => Instrument::Cowbell,
        P_CY_LEVEL | P_CY_TUNE | P_CY_TONE | P_CY_DECAY => Instrument::Cymbal,
        P_RD_LEVEL | P_RD_TUNE => Instrument::Ride,
        P_OH_LEVEL | P_OH_DECAY => Instrument::OpenHat,
        P_CH_LEVEL | P_CH_DECAY => Instrument::ClosedHat,
        _ => return None,
    })
}

impl DrumKit {
    /// The family the strip of panel control `index` mixes on this kit —
    /// `kick` for Platinum Era's `bd` strip. `None` on a machine kit, whose
    /// strips are already named for what they play, for a strip the kit
    /// plays nothing from, and for the rack's own controls.
    #[must_use]
    pub fn strip_family(self, index: usize) -> Option<&'static str> {
        let strip = strip_of_param(index)?;
        match self {
            Self::KitPlatinum => stage::strip_label::<platinum::Family>(strip),
            Self::KitBackline => stage::strip_label::<backline::Family>(strip),
            Self::KitLofi => stage::strip_label::<lofi::Family>(strip),
            _ => None,
        }
    }

    /// What `note` plays on a kit that names its sounds: the family and the
    /// sound's number in it from 1 (`snare`, 12), or Basement Twelve's own
    /// name for the pad with no number. `None` on a machine kit and for a
    /// silent note.
    #[must_use]
    pub fn sound_name(self, note: u8) -> Option<(&'static str, Option<usize>)> {
        match self {
            Self::KitPlatinum => stage::pad::<platinum::Family>(note).map(|(f, k)| (f.name(), Some(k + 1))),
            Self::KitBackline => stage::pad::<backline::Family>(note).map(|(f, k)| (f.name(), Some(k + 1))),
            Self::KitLofi => stage::pad::<lofi::Family>(note).map(|(f, k)| (f.name(), Some(k + 1))),
            Self::KitBasement => kit_basement::pad(note).map(|pad| (pad.name(), None)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drum_rack::{P_ACCENT, P_KIT};

    /// Platinum Era's strips are its families, and its keys its sounds.
    #[test]
    fn platinum_names_its_strips_and_keys_by_family() {
        let kit = DrumKit::KitPlatinum;
        assert_eq!(kit.strip_family(P_BD_LEVEL), Some("kick"));
        assert_eq!(kit.strip_family(P_SD_TUNE), Some("snare"));
        assert_eq!(kit.strip_family(P_OH_DECAY), Some("openhat"));
        assert_eq!(kit.strip_family(P_LT_LEVEL), None, "a tom strip on a kit with no toms");
        assert_eq!(kit.strip_family(P_KIT), None);
        assert_eq!(kit.strip_family(P_ACCENT), None);
        assert_eq!(kit.sound_name(platinum::FIRST), Some(("kick", Some(1))));
        assert_eq!(kit.sound_name(platinum::FIRST - 1), None, "a silent note has no name");
    }

    /// A machine keeps its own panel's names: nothing is renamed on an 808.
    #[test]
    fn a_machine_kit_renames_nothing() {
        for index in 0..crate::drum_rack::PARAM_COUNT {
            assert_eq!(DrumKit::Kit808.strip_family(index), None);
        }
        assert_eq!(DrumKit::Kit808.sound_name(36), None);
    }
}
