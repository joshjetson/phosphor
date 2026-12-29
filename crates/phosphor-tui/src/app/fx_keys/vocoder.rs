//! Keys → the vocoder's panel: how each control moves, the `sound` row that
//! recalls a whole setting, the key row that picks the voice (or, on the
//! mic's own track, the carrier), and `f`, the hold.
//!
//! The panel answers to the house grammar `fx_keys` holds once. What is
//! here is each control's step: decibels in decibels, times and the band
//! edges geometrically because the ear hears them that way, the band count
//! along the counts the bank is designed for, the robot's note by
//! semitones and an octave a stride.

use super::*;

use crate::ui::fx::{voc_row_live, voc_why_not, VOC_LIST_ORDER, VOC_ROWS, VOC_ROW_KEY};
use phosphor_app::sidechain::KeyAt;
use phosphor_dsp::fx::vocoder::{
    natural_param, recall, step_count, Carrier, PARAM_ATTACK_MS, PARAM_BANDS, PARAM_CARRIER, PARAM_CHORUS,
    PARAM_FORMANT, PARAM_GATE_DB, PARAM_HIGH_HZ, PARAM_HOLD, PARAM_LOW_HZ, PARAM_NOTE, PARAM_OUT_DB,
    PARAM_RELEASE_MS, PARAM_SIB_GATE, PARAM_SOUND, PARAM_VOICE, PARAM_VOICE_DB, PARAM_WIDTH, SOUNDS,
};

impl App {
    /// One key on the vocoder's panel. j/k walk it in the front panel's
    /// reading order; Enter on the key row opens the list of tracks, as on
    /// the compressor's source row; `f` is the hold from anywhere on it.
    pub(super) fn handle_vocoder_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let row = self.nav.clip_view.fx.band.min(VOC_ROWS - 1);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.walk_vocoder_rows(1),
            KeyCode::Char('k') | KeyCode::Up => self.walk_vocoder_rows(-1),
            KeyCode::Enter if row == VOC_ROW_KEY => self.pick_vocoder_key(),
            KeyCode::Char('f') => self.toggle_vocoder_hold(),
            _ => self.handle_knob_panel_keys(key, VOC_ROWS, Self::adjust_vocoder_control),
        }
    }

    /// The cursor `delta` rows on, in the order the panel draws them. A
    /// held control keeps it, as on every list panel.
    fn walk_vocoder_rows(&mut self, delta: i32) {
        let fx = &mut self.nav.clip_view.fx;
        if !fx.locked {
            fx.band = VOC_LIST_ORDER.step(fx.band.min(VOC_ROWS - 1), delta, VOC_ROWS);
        }
    }

    /// Whether the open vocoder's row `row` turns, saying why when not.
    fn vocoder_row_turns(&mut self, row: usize) -> bool {
        let Some(params) = self.fx_params() else { return false };
        if voc_row_live(&self.nav, params, row) {
            return true;
        }
        let why = voc_why_not(&self.nav, params, row);
        self.flash(why);
        false
    }

    /// Enter on the key row: the list of tracks the voice, or the carrier,
    /// can come from.
    fn pick_vocoder_key(&mut self) {
        if self.vocoder_row_turns(VOC_ROW_KEY) {
            self.open_side_picker();
        }
    }

    /// `f`: the hold in, the voice's bands frozen where they are, or out.
    fn toggle_vocoder_hold(&mut self) {
        let Some(params) = self.fx_params() else { return };
        let on = params.get(PARAM_HOLD).copied().unwrap_or(0.0) < 0.5;
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, PARAM_HOLD, f32::from(on));
        self.flash(if on { "hold on \u{00b7} the voice is frozen \u{00b7} f lets go" } else { "hold off \u{00b7} the voice moves again" });
    }

    /// Turn the vocoder row under the cursor.
    pub(super) fn adjust_vocoder_control(&mut self, delta: i32, coarse: bool) {
        let row = self.nav.clip_view.fx.band.min(VOC_ROWS - 1);
        if !self.vocoder_row_turns(row) {
            return;
        }
        if row == VOC_ROW_KEY {
            if let Some(at) = KeyAt::panel(&self.nav) {
                self.step_slot_key(at, delta);
            }
            return;
        }
        let Some(info) = natural_param(row) else { return };
        let Some(params) = self.fx_params() else { return };
        let current = params.get(row).copied().unwrap_or(info.default);
        let stride = |fine: f32, big: f32| current + delta as f32 * if coarse { big } else { fine };
        let geometric = |fine: f32, big: f32| {
            let factor = if coarse { big } else { fine };
            if delta > 0 { current * factor } else { current / factor }
        };
        let next = match row {
            PARAM_SOUND => step_list(current, delta, SOUNDS.len()),
            PARAM_CARRIER => step_list(current, delta, Carrier::ALL.len()),
            PARAM_CHORUS => step_list(current, delta, 3),
            // A switch turns rather than toggles: right is the second
            // position, as on every other switch on a panel.
            PARAM_HOLD | PARAM_VOICE | PARAM_SIB_GATE => f32::from(delta > 0),
            PARAM_BANDS if coarse => step_count(step_count(current, delta), delta),
            PARAM_BANDS => step_count(current, delta),
            PARAM_GATE_DB | PARAM_VOICE_DB => stride(1.0, 6.0),
            PARAM_OUT_DB => stride(GAIN_FINE, GAIN_COARSE),
            PARAM_ATTACK_MS | PARAM_RELEASE_MS => geometric(1.15, 2.0),
            // A semitone a press, a fifth a stride: the edges in hertz,
            // rounded to the hertz.
            PARAM_LOW_HZ | PARAM_HIGH_HZ => geometric(1.059_463, 1.5).round(),
            PARAM_WIDTH => stride(0.05, 0.2),
            PARAM_FORMANT => stride(1.0, 3.0),
            PARAM_NOTE => stride(1.0, 12.0).round(),
            _ => stride(1.0, 10.0),
        };
        let next = next.clamp(info.min, info.max);
        if next == current {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, row, next);
        if row == PARAM_SOUND {
            self.recall_vocoder_sound(slot, next as usize);
        }
    }

    /// Write a sound's whole setting, on both sides — its carrier only
    /// when it brings one of its own, so `choir` on a synth track keeps
    /// the synth singing. The writes fold into the one undo step the row's
    /// own turn began.
    fn recall_vocoder_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        self.flash(format!("sound: {}", SOUNDS[index].name));
    }
}
