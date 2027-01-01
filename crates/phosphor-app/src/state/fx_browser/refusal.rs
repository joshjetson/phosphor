//! Why a row of the effects browser cannot go where the browser is open,
//! asked of every row as it is drawn and again when it is chosen — one
//! answer, so the dimmed row and the word said on Enter never disagree.

use super::catalog::Entry;
use crate::state::NavState;

/// What a MIDI effect offered to a circle is told.
pub const MIDI_REFUSED: &str = "midi effects play a track's notes \u{b7} not a loop";

/// What a MIDI effect offered to a Dream layer is told.
pub const LAYER_MIDI_REFUSED: &str = "midi effects play the track's notes \u{b7} put them on the track's rack";

/// What a process offered to a circle is told.
pub const PROCESS_REFUSED: &str = "auto chop works on clips \u{b7} not on a loop";

impl NavState {
    /// Why `entry` cannot be added to the strip — or the circle — the
    /// browser is open for, in words; `None` when it can.
    #[must_use]
    pub fn fx_entry_refusal(&self, entry: Entry) -> Option<String> {
        if self.loop_fx().is_some() {
            return match entry {
                Entry::Fx(fx) if crate::fx::too_late_for_a_loop(fx) => Some(crate::playground::fx::latent_refused(fx)),
                Entry::Fx(_) => None,
                Entry::Midi(_) => Some(MIDI_REFUSED.into()),
                Entry::Process(_) => Some(PROCESS_REFUSED.into()),
                Entry::Plugins => Some(crate::playground::fx::PLUGINS_REFUSED.into()),
            };
        }
        // A Dream layer takes its own short chain of built-in effects.
        if let Some(layer) = self.rack_layer() {
            return match entry {
                Entry::Fx(fx) => crate::dream::fx::refused(layer, fx),
                Entry::Midi(_) => Some(LAYER_MIDI_REFUSED.into()),
                Entry::Process(_) => Some(PROCESS_REFUSED.into()),
                Entry::Plugins => Some(crate::dream::fx::plugins_refused(layer)),
            };
        }
        let track = self.current_track()?;
        match entry {
            Entry::Fx(fx) => crate::fx::refused_on(track, fx).map(str::to_string),
            Entry::Midi(midi) => track.midi_fx_add_refusal(midi),
            Entry::Process(_) => crate::sampler::chop::source::source(self).err(),
            Entry::Plugins => crate::fx::refused_on(track, crate::state::FxType::Eq).map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{initial_tracks, FxType, InstrumentType, MidiFxType};
    use phosphor_core::project::{TrackHandle, TrackKind};

    fn with_synth() -> NavState {
        let mut nav = NavState::new(initial_tracks());
        nav.add_instrument_track(InstrumentType::Synth, 40, std::sync::Arc::new(TrackHandle::new(40, TrackKind::Instrument)));
        nav
    }

    /// A synth track takes every effect and every MIDI effect; its auto
    /// chop wants a clip first.
    #[test]
    fn a_synth_track_takes_the_effects_and_the_chop_wants_a_clip() {
        let nav = with_synth();
        assert_eq!(nav.current_track().map(|t| t.kind), Some(TrackKind::Instrument));
        for fx in FxType::ALL {
            assert_eq!(nav.fx_entry_refusal(Entry::Fx(*fx)), None, "{fx:?}");
        }
        assert_eq!(nav.fx_entry_refusal(Entry::Midi(MidiFxType::Arp)), None);
        assert_eq!(nav.fx_entry_refusal(Entry::Plugins), None);
        let chop = nav.fx_entry_refusal(Entry::Process(super::super::Process::AutoChop));
        assert!(chop.is_some_and(|w| w.contains("clip")), "a chop with nothing to chop was offered");
    }

    /// The master takes the effects; MIDI effects and the chop are listed
    /// and refused in words.
    #[test]
    fn the_master_refuses_the_midi_effects_in_words() {
        let mut nav = with_synth();
        nav.track_cursor = nav.tracks.iter().position(|t| t.is_master()).unwrap();
        assert_eq!(nav.fx_entry_refusal(Entry::Fx(FxType::Reverb)), None);
        let midi = nav.fx_entry_refusal(Entry::Midi(MidiFxType::Arp)).unwrap();
        assert!(midi.contains("instrument"), "{midi}");
        assert!(nav.fx_entry_refusal(Entry::Process(super::super::Process::AutoChop)).is_some());
    }
}
