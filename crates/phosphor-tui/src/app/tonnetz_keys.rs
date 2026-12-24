//! App methods: the Tonnetz panel's own keys, and learning a pad grid.
//!
//! `r` on the pads asks for two pads, the bottom-left one and the one
//! above it: the first is where the grid starts, the distance between them
//! is how many notes a row holds — four or eight for rows from a first
//! note, ten for the Launchpad's Programmer mode. Both land on the knobs as
//! one undo step, so the learn is only a quick way to turn them.

use super::*;
use crate::state::MidiFxType;
use phosphor_core::midi_fx::tonnetz::pads::Grid;
use phosphor_core::midi_fx::tonnetz::{
    walk::Walk, Mode, TONNETZ_FIRST_PARAM, TONNETZ_PADS_PARAM, TONNETZ_START_PARAM, TRIAD_LABELS,
};
use phosphor_core::midi_fx::MidiFxCue;

impl App {
    /// The open Tonnetz: its track and slot, and its mode.
    fn open_tonnetz(&self) -> Option<(usize, usize, Mode)> {
        let slot = self.nav.clip_view.fx.midi_slot?;
        let track_index = self.nav.track_cursor;
        let instance = self.nav.tracks.get(track_index)?.midi_fx.get(slot)?;
        if instance.fx_type != MidiFxType::Tonnetz {
            return None;
        }
        Some((track_index, slot, crate::state::tonnetz_mode(&instance.params)))
    }

    /// The Tonnetz panel's own keys: `g` back to the start chord, `G` the
    /// chord now as the start (one undo step) — on the grid, the chord the
    /// rows are laid round — `x` a latched chord
    /// stopped, `r` a pad grid learnt. Nothing on another device.
    pub(crate) fn tonnetz_key(&mut self, slot: usize, key: char) {
        let track_index = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_index) else { return };
        let Some(instance) = track.midi_fx.get(slot).filter(|i| i.fx_type == MidiFxType::Tonnetz) else { return };
        if instance.bypass {
            return self.flash("the tonnetz is bypassed \u{00b7} b turns it back on");
        }
        let start = instance.params.get(TONNETZ_START_PARAM).copied().unwrap_or(0.0).round() as usize;
        let word = track.handle.as_ref().map_or(0, |h| h.walk.load(std::sync::atomic::Ordering::Relaxed));
        let cue = |app: &mut Self, cue: MidiFxCue| {
            if let Some(track_id) = app.nav.tracks.get(track_index).and_then(|t| t.mixer_id) {
                let _ = app.engine.shared.mixer_command_tx.send(MixerCommand::CueMidiFx { track_id, slot, cue });
            }
        };
        match key {
            'g' => {
                cue(self, MidiFxCue::Home);
                self.flash(format!("back home to {} \u{00b7} G makes the chord here home", TRIAD_LABELS[start.min(23)]));
            }
            'G' => {
                let Some((walk, _)) = Walk::from_bits(word) else {
                    return self.flash("no walk yet \u{00b7} play a key first");
                };
                let here = walk.chord.index();
                self.set_midi_fx_param(track_index, slot, TONNETZ_START_PARAM, f32::from(here));
                let name = TRIAD_LABELS[usize::from(here)];
                // On the grid the start chord is where the rows are laid.
                if self.open_tonnetz().is_some_and(|(_, _, mode)| mode == Mode::Grid) {
                    return self.flash(format!("start is now {name} \u{00b7} F4 plays it \u{00b7} u undoes"));
                }
                self.flash(format!("start is now {name} \u{00b7} g comes back here"));
            }
            'r' => {
                if self.open_tonnetz().is_none_or(|(_, _, mode)| mode != Mode::Pads) {
                    return self.flash("r learns a pad grid \u{00b7} turn mode to pads first");
                }
                self.nav.clip_view.fx.pad_learn = Some(None);
                self.flash("hit the bottom-left pad \u{00b7} esc cancels");
            }
            _ => {
                cue(self, MidiFxCue::Silence);
                self.flash("stopped \u{00b7} the next key plays from here");
            }
        }
    }

    /// Whether the next pad hit is an answer to `r` rather than a note.
    pub(crate) fn pad_learn_armed(&self) -> bool {
        self.nav.clip_view.fx.pad_learn.is_some()
    }

    /// A pad hit while learning: the bottom-left pad first, then the one
    /// above it, and the knobs set from the two.
    pub(crate) fn learn_pad(&mut self, note: u8) {
        let Some((track_index, slot, _)) = self.open_tonnetz() else {
            self.nav.clip_view.fx.pad_learn = None;
            return;
        };
        let Some(first) = self.nav.clip_view.fx.pad_learn.flatten() else {
            self.nav.clip_view.fx.pad_learn = Some(Some(note));
            return self.flash("now the pad just above it \u{00b7} esc cancels");
        };
        if note <= first {
            return self.flash("that pad is not above it \u{00b7} hit the one just above");
        }
        let params = &self.nav.tracks[track_index].midi_fx[slot].params;
        let grid = Grid::from_index(params.get(TONNETZ_PADS_PARAM).copied().unwrap_or(3.0).round() as u8);
        let stride = note - first;
        let Some(learnt) = grid.with_stride(stride) else {
            self.nav.clip_view.fx.pad_learn = None;
            return self.flash(format!("rows {stride} apart \u{00b7} need 4, 8 or 10 \u{00b7} r tries again"));
        };
        self.nav.clip_view.fx.pad_learn = None;
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMidiFx { track_idx: track_index });
        self.write_midi_fx_param(track_index, slot, TONNETZ_PADS_PARAM, f32::from(learnt.index()));
        if learnt != Grid::Launchpad {
            self.write_midi_fx_param(track_index, slot, TONNETZ_FIRST_PARAM, f32::from(first));
        }
        self.nav.commit_undo(before, "learn pads");
        if learnt == Grid::Launchpad {
            return self.flash("pads learnt \u{00b7} Programmer mode \u{00b7} u undoes");
        }
        let words = phosphor_core::midi_fx::tonnetz::pads::GRID_LABELS[usize::from(learnt.index())];
        self.flash(format!("pads learnt \u{00b7} {words} from {} \u{00b7} u undoes", phosphor_app::format::note_name(first)));
    }

    /// Put a learn the player walked away from back: the panel closed, the
    /// device gone, or its mode turned off the pads.
    pub(crate) fn reconcile_pad_learn(&mut self) {
        if self.pad_learn_armed() && self.open_tonnetz().is_none_or(|(_, _, mode)| mode != Mode::Pads) {
            self.nav.clip_view.fx.pad_learn = None;
        }
    }
}
