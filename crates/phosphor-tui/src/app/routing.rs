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

/// The pan's stride: five of its twentieths, a quarter of the way to an end.
pub(super) const PAN_STRIDE: i32 = 5;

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

    /// `H`/`L` on the pan or a send: the heavier step each has — a quarter
    /// of the pan's travel, ten percent of a send.
    pub(crate) fn stride_routing(&mut self, up: bool) {
        let stride = match self.mix_of(self.nav.track_element) {
            Some(Mix::Send(_)) => phosphor_app::sends::STRIDE,
            _ => PAN_STRIDE,
        };
        self.step_routing(if up { stride } else { -stride });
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
            Mix::Eq(knob) => self.step_eq(track, knob, steps),
        }
    }

    /// One press of track `index`'s pan, and what it now reads.
    fn step_pan(&mut self, index: usize, steps: i32) {
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        let pan = track.adjust_pan(steps);
        let text = match track.external_out() {
            Some(_) => phosphor_app::midi_out::pan_words(pan),
            None => format!("pan: {}", pan_label(pan)),
        };
        self.commit_routing(index, undo_before, text);
    }

    /// `steps` percent on track `index`'s send into the return in `slot`.
    pub(crate) fn step_send(&mut self, index: usize, slot: ReturnSlot, steps: i32) {
        let Some(now) = self.nav.tracks.get(index).map(|t| t.send(slot)) else { return };
        self.set_send(index, slot, phosphor_app::sends::stepped(now, steps));
    }

    /// Track `index`'s send into the return in `slot` set to linear `gain`,
    /// as one undo step a gesture, said as the return it feeds and the
    /// percentage: `send B → dly: 35% (−18 dB)`.
    pub(crate) fn set_send(&mut self, index: usize, slot: ReturnSlot, gain: f32) {
        use phosphor_app::sends;
        // A send into a slot with no return in it — a knob learned onto a
        // return since deleted — is refused, not opened into nothing.
        if self.nav.return_row(slot).is_none() {
            return self.flash(format!("no return {} \u{00b7} a on a return row adds one", phosphor_app::state::returns::slot_letter(slot)));
        }
        if self.nav.tracks.get(index).is_some_and(|t| t.external_out().is_some()) {
            return self.flash(phosphor_app::midi_out::NO_SENDS);
        }
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index) else { return };
        let gain = track.set_send(slot, gain);
        let label = self.nav.send_label(slot);
        let text = if gain <= 0.0 {
            format!("{label}: off")
        } else {
            format!("{label}: {} ({})", sends::words(gain), sends::db_words(gain))
        };
        self.commit_routing(index, undo_before, text);
    }

    /// `Enter` on a return's `pst`/`pre` cell: the tracks feed it from
    /// before their faders, or after — one undo step, said in words.
    pub(crate) fn toggle_pre_fader(&mut self, index: usize) {
        let undo_before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMix { track_idx: index });
        let Some(track) = self.nav.tracks.get_mut(index).filter(|t| t.return_slot().is_some()) else { return };
        track.pre_fader = !track.pre_fader;
        let pre = track.pre_fader;
        self.nav.commit_undo(undo_before, "pre/post");
        self.sync_routing(index);
        let letter = self.nav.row_tag(index);
        self.flash(if pre {
            format!("return {letter}: sends from before the faders (pre)")
        } else {
            format!("return {letter}: sends from after the faders (post)")
        });
    }

    /// Ask for an exact amount for track `index`'s send into the return in
    /// `slot`, what it reads now offered; `first` is a digit already typed,
    /// which starts the answer.
    pub(crate) fn ask_send_amount(&mut self, index: usize, slot: ReturnSlot, first: Option<char>) {
        let Some(now) = self.nav.tracks.get(index).map(|t| t.send(slot)) else { return };
        let reading = phosphor_app::sends::words(now);
        self.nav.input_modal.open_named(crate::state::InputModalKind::SendAmount { track: index, slot }, &reading);
        if let Some(digit) = first {
            self.nav.input_modal.type_char(digit);
        }
    }

    /// The amount typed for a send: `35`, `35%`, `off`.
    pub(crate) fn send_amount_typed(&mut self, index: usize, slot: ReturnSlot, text: &str) {
        // Enter on the reading as it was offered leaves the send alone: an
        // old song's 71% is a gain between whole percentages, and taking
        // it at its word would move it.
        let now = self.nav.tracks.get(index).map_or(0.0, |t| t.send(slot));
        if text.trim() == phosphor_app::sends::words(now) {
            return;
        }
        match phosphor_app::sends::parse(text) {
            Some(gain) => {
                // Typed, it goes where it is put, off its lane.
                let param = phosphor_app::envelope::Param::Control(phosphor_app::lfo::Target::Send(slot));
                self.nav.take_over_lane(index, param);
                self.set_send(index, slot, gain);
            }
            None => self.flash(format!(
                "\"{}\" is not an amount \u{00b7} type 0 to 100, or off",
                phosphor_app::state::elide_right(text.trim(), 12)
            )),
        }
    }

    /// A routing step's undo — one per gesture, however many presses — its
    /// way to the engine and its words.
    fn commit_routing(&mut self, index: usize, undo_before: crate::state::undo::StateSlice, text: String) {
        self.nav.commit_undo_coalesced(undo_before, "routing", crate::state::undo::UndoGesture::Routing { track_idx: index });
        self.sync_routing(index);
        self.flash(text);
    }
}
