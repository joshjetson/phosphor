//! App methods: the mixer (Space 4) — open it, close it, and everything a
//! control on a strip does. Each is one function the keys (`mixer_keys`)
//! and the mouse both call, so the two can never do different things.
//!
//! The rules are `phosphor_app::state::mixer_view`'s and
//! `phosphor_app::state::channel_eq`'s; what a fader, a pan, a send, mute,
//! solo and arm do is the tracks pane's own (`step_mix`, `toggle_mute`,
//! `solo_key`, `arm_key`), so a strip turned here reads, undoes and reaches
//! the engine exactly as one turned on its row.

use super::*;
use crate::state::undo::{UndoGesture, UndoScope};
use phosphor_app::midi_learn::Mix;
use phosphor_app::state::channel_eq::EqKnob;
use phosphor_app::state::mixer_view::MixControl;
use phosphor_dsp::fx::channel_eq::EqSettings;

impl App {
    /// Space 4: the mixer up, or — up already — down again.
    pub(crate) fn toggle_mixer(&mut self) {
        if self.nav.mixer.open {
            return self.close_mixer();
        }
        if self.nav.practice.open {
            self.close_practice();
        }
        self.nav.mixer.open = true;
        self.nav.mixer.held = false;
        // A cell held on the tracks pane is let go: the mixer has the keys.
        self.nav.element_locked = false;
        self.nav.keep_strip_in_view();
        self.flash("mixer \u{00b7} h/l strips \u{00b7} j/k controls \u{00b7} enter holds");
    }

    /// Back to the song's screen, the cursor on the strip the mixer was on.
    pub(crate) fn close_mixer(&mut self) {
        self.nav.mixer.open = false;
        self.nav.mixer.held = false;
        self.nav.keep_cursor_in_view();
    }

    /// Enter on the control under the cursor: a switch thrown, a knob or a
    /// fader held for h/l and j/k — or let go.
    pub(crate) fn mix_enter(&mut self) {
        let control = self.nav.mix_control();
        if control.is_switch() {
            return self.throw_mix_switch(control);
        }
        self.nav.mixer.held = !self.nav.mixer.held;
    }

    /// The switch `control` on the cursor's strip, thrown.
    pub(crate) fn throw_mix_switch(&mut self, control: MixControl) {
        let row = self.nav.track_cursor;
        match control {
            MixControl::EqIn => self.edit_eq(row, None, |eq| eq.on = !eq.on),
            MixControl::LowCut => self.edit_eq(row, None, |eq| eq.low_cut = !eq.low_cut),
            MixControl::PrePost => self.toggle_pre_fader(row),
            MixControl::Mute => self.nav.toggle_mute(),
            MixControl::Solo => self.solo_key(),
            MixControl::Arm => self.arm_key(),
            MixControl::Mono => self.toggle_mono(),
            MixControl::Eq(_) | MixControl::Send(_) | MixControl::Pan | MixControl::Fader => {}
        }
    }

    /// The control under the cursor turned `steps` presses — `stride` for
    /// the heavier step each has: 3 dB of EQ or an octave of its mid, ten
    /// percent of a send, a quarter of the pan, six decibels of fader.
    pub(crate) fn turn_mix(&mut self, steps: i32, stride: bool) {
        let row = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(row) else { return };
        let up = steps > 0;
        match self.nav.mix_control() {
            MixControl::Eq(knob) => self.step_eq(row, knob, if stride { steps * EqKnob::STRIDE } else { steps }),
            MixControl::Send(place) => {
                let Some(slot) = self.nav.return_at_place(place) else { return };
                self.step_send(row, slot, if stride { steps * phosphor_app::sends::STRIDE } else { steps });
            }
            MixControl::Pan => self.step_mix(row, Mix::Pan, if stride { steps * super::routing::PAN_STRIDE } else { steps }),
            MixControl::Fader => {
                let steps = if stride { track.stride_steps(up) } else { steps };
                self.step_mix(row, Mix::Volume, steps);
            }
            // A switch turned is thrown, as a click on it throws it: up on,
            // down off.
            control => {
                if self.mix_switch_on(row, control) != up {
                    self.throw_mix_switch(control);
                }
            }
        }
    }

    /// Whether a switch on strip `row` is on.
    pub(crate) fn mix_switch_on(&self, row: usize, control: MixControl) -> bool {
        let Some(track) = self.nav.tracks.get(row) else { return false };
        match control {
            MixControl::EqIn => track.eq.on,
            MixControl::LowCut => track.eq.low_cut,
            MixControl::PrePost => track.pre_fader,
            MixControl::Mute => track.muted,
            MixControl::Solo => track.soloed,
            MixControl::Arm => track.armed,
            MixControl::Mono => self.nav.master.mono,
            _ => false,
        }
    }

    /// Backspace, Delete or a double click: the control under the cursor
    /// back to where a new strip has it — the knob centred, the send off,
    /// the fader at its default, the switch as it starts.
    pub(crate) fn reset_mix(&mut self) {
        let row = self.nav.track_cursor;
        if self.nav.tracks.get(row).is_none() {
            return;
        }
        match self.nav.mix_control() {
            MixControl::Eq(knob) => {
                self.edit_eq(row, Some(knob), |eq| knob.reset(eq));
                self.flash(format!("{} back to {}", knob.label(), knob.words(&EqSettings::FLAT)));
            }
            MixControl::Send(place) => {
                if let Some(slot) = self.nav.return_at_place(place) {
                    self.set_send(row, slot, 0.0);
                }
            }
            MixControl::Pan => self.centre_pan(row),
            MixControl::Fader => self.reset_level(row),
            // Each switch as a new strip has it: EQ in, the rest off.
            control => {
                let starts_on = control == MixControl::EqIn;
                if self.mix_switch_on(row, control) != starts_on {
                    self.throw_mix_switch(control);
                }
            }
        }
    }

    /// Strip `row`'s pan back to the middle, in the pan's own steps — the
    /// mixer's reset, and a double click on a track header's pan.
    pub(crate) fn centre_pan(&mut self, row: usize) {
        let Some(track) = self.nav.tracks.get(row) else { return };
        let steps = -(track.pan / phosphor_app::state::TrackState::PAN_STEP).round() as i32;
        self.step_mix(row, Mix::Pan, steps);
    }

    /// Strip `row`'s fader back to where a new track has it, said — the
    /// mixer's reset, and a double click on a track header's level.
    pub(crate) fn reset_level(&mut self, row: usize) {
        if self.nav.tracks.get(row).is_none() {
            return;
        }
        self.nav.reset_fader(row);
        self.flash(format!("fader back to {} dB", phosphor_app::format::fader_db(self.nav.tracks[row].volume)));
    }

    /// `steps` presses of EQ knob `knob` on strip `row`, said in words.
    pub(crate) fn step_eq(&mut self, row: usize, knob: EqKnob, steps: i32) {
        if self.nav.tracks.get(row).is_some_and(|t| t.external_out().is_some()) {
            return self.flash(phosphor_app::midi_out::NO_AUDIO);
        }
        self.edit_eq(row, Some(knob), |eq| knob.step(eq, steps));
        if let Some(track) = self.nav.tracks.get(row) {
            let out = if track.eq.on { "" } else { " \u{00b7} EQ is out, e puts it in" };
            self.flash(format!("{}{out}", knob.status(&track.eq)));
        }
    }

    /// Strip `row`'s channel EQ changed by `edit`: one undo step — a ride
    /// of one knob folds into one — told to the engine. A switch says what
    /// it did.
    pub(crate) fn edit_eq(&mut self, row: usize, knob: Option<EqKnob>, edit: impl FnOnce(&mut EqSettings)) {
        let Some(track) = self.nav.tracks.get(row).filter(|t| !t.is_master()) else { return };
        // A hardware synth's strip has no sound here for the EQ to shape.
        if track.external_out().is_some() {
            return self.flash(phosphor_app::midi_out::NO_AUDIO);
        }
        let was = track.eq;
        let before = self.nav.undo_checkpoint(UndoScope::TrackMix { track_idx: row });
        let mut eq = was;
        edit(&mut eq);
        self.nav.tracks[row].eq = eq;
        match knob {
            Some(knob) => self.nav.commit_undo_coalesced(before, "EQ", UndoGesture::Eq { track_idx: row, knob }),
            None => self.nav.commit_undo(before, "EQ"),
        }
        self.sync_eq(row);
        if knob.is_none() && eq.on != was.on {
            self.flash(if eq.on { "EQ in" } else { "EQ out \u{00b7} the knobs are kept" });
        } else if knob.is_none() && eq.low_cut != was.low_cut {
            self.flash(if eq.low_cut { "low cut on \u{00b7} 80 Hz and below rolled off" } else { "low cut off" });
        }
    }

    /// `y` in the mixer: the strip's EQ copied.
    pub(crate) fn copy_eq(&mut self) {
        let Some(track) = self.nav.current_track().filter(|t| !t.is_master()) else {
            return self.flash("the master has no EQ \u{00b7} pick a strip");
        };
        self.nav.mixer.clipboard = Some(track.eq);
        let name = self.nav.strip_name(self.nav.track_cursor);
        self.flash(format!("EQ of {name} copied \u{00b7} p pastes it on a strip"));
    }

    /// `p` in the mixer: the copied EQ on the strip, one undo step.
    pub(crate) fn paste_eq(&mut self) {
        let Some(copied) = self.nav.mixer.clipboard else {
            return self.flash("no EQ copied \u{00b7} y on a strip copies its EQ");
        };
        if self.nav.current_track().is_some_and(|t| t.is_master()) {
            return self.flash("the master has no EQ \u{00b7} pick a strip");
        }
        let row = self.nav.track_cursor;
        self.edit_eq(row, None, |eq| *eq = copied);
        let name = self.nav.strip_name(row);
        self.flash(format!("EQ pasted on {name} (u to undo)"));
    }
}
