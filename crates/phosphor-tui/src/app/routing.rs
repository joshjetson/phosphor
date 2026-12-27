//! App methods: a strip's routing — its pan and its sends — stepped from
//! wherever the player reaches it: the track row's cells, a learned knob,
//! the Deck's column knobs.
//!
//! Every road ends in [`App::step_mix`], so a send turned by a knob reads,
//! undoes and reaches the engine exactly as one turned by `h`/`l`.

use super::*;

use phosphor_app::format::pan_label;
use phosphor_app::midi_learn::Mix;
use phosphor_app::state::TrackElement;
use phosphor_core::fx::ReturnSlot;

/// Where a send opens to when it is turned up from silence.
const SEND_FLOOR_DB: f32 = crate::state::TrackState::SEND_FLOOR_DB;

impl App {
    /// The strip control a cell of the track row is: its fader, its pan,
    /// or the send into the return lettered A or B — the first two returns
    /// by place, whatever their slots.
    pub(crate) fn mix_of(&self, element: TrackElement) -> Option<Mix> {
        match element {
            TrackElement::Volume => Some(Mix::Volume),
            TrackElement::Pan => Some(Mix::Pan),
            TrackElement::SendA => self.nav.return_at_place(0).map(Mix::Send),
            TrackElement::SendB => self.nav.return_at_place(1).map(Mix::Send),
            _ => None,
        }
    }

    /// One press of the pan or of a send on the cursor's cell.
    ///
    /// Every road goes through the strip's own arithmetic and then through
    /// [`App::sync_routing`], which is the only thing that tells the audio
    /// thread — a pan that moved on the screen and not in the mix is the
    /// defect this shape exists to make impossible.
    pub(crate) fn step_routing(&mut self, steps: i32) {
        let element = self.nav.track_element;
        match self.mix_of(element) {
            Some(mix @ (Mix::Pan | Mix::Send(_))) => self.step_mix(self.nav.track_cursor, mix, steps),
            _ if matches!(element, TrackElement::SendA | TrackElement::SendB) => {
                self.flash("no return there \u{00b7} spc a adds one");
            }
            _ => {}
        }
    }

    /// One step of a track's fader, pan or send, from anywhere.
    pub(crate) fn step_mix(&mut self, track: usize, mix: Mix, steps: i32) {
        if track >= self.nav.tracks.len() {
            return;
        }
        match mix {
            Mix::Volume => {
                let saved = self.nav.track_cursor;
                self.nav.track_cursor = track;
                self.step_fader(steps);
                self.nav.track_cursor = saved;
            }
            Mix::Pan => self.step_pan(track, steps),
            Mix::Send(slot) => self.step_send(track, slot, steps),
        }
    }

    /// One press of track `index`'s pan, and what it now reads.
    fn step_pan(&mut self, index: usize, steps: i32) {
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        let text = format!("pan: {}", pan_label(track.adjust_pan(steps)));
        self.commit_routing(index, undo_before, text);
    }

    /// One press of track `index`'s send into the return in `slot`.
    fn step_send(&mut self, index: usize, slot: ReturnSlot, steps: i32) {
        let letter = self.nav.return_letter(slot).unwrap_or('?');
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        // A send opens from silence: the first press up takes it to the
        // bottom of the useful travel rather than to −inf + 1 dB, which is
        // a press that does nothing audible.
        let next = match (track.send_db(slot), steps > 0) {
            (None, true) => SEND_FLOOR_DB,
            (None, false) => phosphor_core::fx::SILENT_DB,
            (Some(db), _) => db + steps as f32,
        };
        let gain = track.set_send_db(slot, next);
        let text = if gain <= 0.0 {
            format!("send {letter}: off")
        } else {
            format!("send {letter}: {:+.0} dB", track.send_db(slot).unwrap_or(0.0))
        };
        self.commit_routing(index, undo_before, text);
    }

    /// A routing step's undo — one per gesture, however many presses — its
    /// way to the engine and its words.
    fn commit_routing(&mut self, index: usize, undo_before: crate::state::undo::StateSlice, text: String) {
        self.nav.commit_undo_coalesced(undo_before, "routing", crate::state::undo::UndoGesture::Routing { track_idx: index });
        self.sync_routing(index);
        self.flash(text);
    }
}
