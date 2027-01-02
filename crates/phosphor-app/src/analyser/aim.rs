//! Where the analyser listens: the slot whose panel is on the screen.

use super::Aim;
use crate::state::{ClipTab, FxType, NavState};

impl NavState {
    /// The slot the analyser should listen at now, or `None`: the view is
    /// off, no effect's panel is on the screen, or the one that is has no
    /// chain in the mixer to tap — a circle's or a Dream layer's, whose
    /// effects run elsewhere — or draws no signal, a plugin's.
    #[must_use]
    pub fn analyser_aim(&self) -> Option<Aim> {
        let cv = &self.clip_view;
        let shown = self.analyser_view.on() && self.clip_view_visible && cv.clip_tab == ClipTab::Fx;
        if !shown || cv.fx.midi_slot.is_some() || self.chain_borrowed() {
            return None;
        }
        let slot = cv.fx.slot?;
        if matches!(self.fx_chain_here().get(slot)?.fx_type, FxType::Plugin(_)) {
            return None;
        }
        Some(Aim { target: self.current_track()?.fx_target()?, slot })
    }
}
