//! Keys → the filter's panel: how each control moves, the `sound` row that
//! recalls a whole setting, and the key row that picks what the envelope
//! follows.
//!
//! The panel answers to the house grammar `fx_keys` holds once. What is
//! here is each control's step: the cutoff a semitone a press and an
//! octave a stride, as a filter is swept by ear; times and the rate
//! geometrically; amounts in tenths of an octave.

use super::*;

use crate::ui::fx::{filter_row_live, filter_why_not, FILTER_LIST_ORDER, FILTER_ROWS, FILTER_ROW_KEY};
use phosphor_app::sidechain::KeyAt;
use phosphor_dsp::fx::filter::{
    natural_param, recall, PARAM_ATTACK, PARAM_CUTOFF, PARAM_DIVISION, PARAM_DRIVE, PARAM_ENV_AMOUNT,
    PARAM_LFO_AMOUNT, PARAM_OUTPUT, PARAM_PHASE, PARAM_RATE, PARAM_RELEASE, PARAM_SOUND, PARAM_SYNC, PARAM_TYPE,
    PARAM_WAVE, SOUNDS, TYPES, WAVES,
};
use phosphor_dsp::wavetable::lfo::DIVISIONS;

/// A semitone, as a ratio: the cutoff's step.
const SEMITONE: f32 = 1.059_463_1;

impl App {
    /// One key on the filter's panel. j/k walk it in the front panel's
    /// reading order; Enter on the key row opens the list of tracks, as on
    /// the compressor's source row.
    pub(super) fn handle_filter_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let row = self.nav.clip_view.fx.band.min(FILTER_ROWS - 1);
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.walk_filter_rows(1),
            KeyCode::Char('k') | KeyCode::Up => self.walk_filter_rows(-1),
            KeyCode::Enter if row == FILTER_ROW_KEY => {
                if self.filter_row_turns(FILTER_ROW_KEY) {
                    self.open_side_picker();
                }
            }
            _ => self.handle_knob_panel_keys(key, FILTER_ROWS, Self::adjust_filter_control),
        }
    }

    /// The cursor `delta` rows on, in the order the panel draws them. A
    /// held control keeps it, as on every list panel.
    fn walk_filter_rows(&mut self, delta: i32) {
        let fx = &mut self.nav.clip_view.fx;
        if !fx.locked {
            fx.band = FILTER_LIST_ORDER.step(fx.band.min(FILTER_ROWS - 1), delta, FILTER_ROWS);
        }
    }

    /// Whether the open filter's row `row` turns, saying why when not.
    fn filter_row_turns(&mut self, row: usize) -> bool {
        let Some(params) = self.fx_params() else { return false };
        if filter_row_live(&self.nav, params, row) {
            return true;
        }
        let why = filter_why_not(&self.nav, row);
        self.flash(why);
        false
    }

    /// Turn the filter row under the cursor.
    pub(super) fn adjust_filter_control(&mut self, delta: i32, coarse: bool) {
        let row = self.nav.clip_view.fx.band.min(FILTER_ROWS - 1);
        if !self.filter_row_turns(row) {
            return;
        }
        if row == FILTER_ROW_KEY {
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
            PARAM_TYPE => step_list(current, delta, TYPES.len()),
            PARAM_WAVE => step_list(current, delta, WAVES.len()),
            PARAM_DIVISION => step_list(current, delta, DIVISIONS.len()),
            // A switch turns rather than toggles: right is the second
            // position, as on every other switch on a panel.
            PARAM_SYNC => f32::from(delta > 0),
            // A semitone a press and an octave a stride, held to the hertz
            // so a readout never shows a long tail.
            PARAM_CUTOFF => geometric(SEMITONE, 2.0).round(),
            PARAM_RATE => geometric(1.05, 2.0),
            PARAM_ATTACK | PARAM_RELEASE => geometric(1.15, 2.0),
            PARAM_DRIVE | PARAM_OUTPUT => stride(GAIN_FINE, GAIN_COARSE),
            PARAM_LFO_AMOUNT | PARAM_ENV_AMOUNT => stride(0.1, 1.0),
            PARAM_PHASE => stride(15.0, 90.0),
            _ => stride(1.0, 10.0),
        };
        let next = next.clamp(info.min, info.max);
        if next == current {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, row, next);
        if row == PARAM_SOUND {
            self.recall_filter_sound(slot, next as usize);
        }
    }

    /// Write a sound's whole setting, on both sides: every control but the
    /// output, which is the player's. The writes fold into the one undo
    /// step the row's own turn began.
    fn recall_filter_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        self.flash(format!("sound: {}", SOUNDS[index].name));
    }
}
