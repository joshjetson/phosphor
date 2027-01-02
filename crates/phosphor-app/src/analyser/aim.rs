//! Where the analyser listens: the slot whose panel is on the screen.

use phosphor_core::fx::tap::TapAt;

use super::Aim;
use crate::state::{ClipTab, FxType, NavState};

impl NavState {
    /// The slot the analyser should listen at now, or `None`: the view is
    /// off, no effect's panel is on the screen, or the one that is draws
    /// no signal — a MIDI effect's, a plugin's. The panel is on a
    /// playground circle's effects while the playground's fx panel has
    /// them, on a Dream layer's while its rack does, else on a strip's.
    #[must_use]
    pub fn analyser_aim(&self) -> Option<Aim> {
        let cv = &self.clip_view;
        let slot = cv.fx.slot.filter(|_| self.analyser_view.on() && cv.fx.midi_slot.is_none())?;
        if matches!(self.fx_chain_here().get(slot)?.fx_type, FxType::Plugin(_)) {
            return None;
        }
        if let Some(circle) = self.loop_fx() {
            return Some(Aim { at: TapAt::Circle(circle.id), slot });
        }
        if !(self.clip_view_visible && cv.clip_tab == ClipTab::Fx) {
            return None;
        }
        let at = match self.layer_rack() {
            Some((track, part)) => TapAt::Layer { track: self.tracks.get(track)?.mixer_id?, part },
            None => TapAt::Strip(self.current_track()?.fx_target()?),
        };
        Some(Aim { at, slot })
    }
}
