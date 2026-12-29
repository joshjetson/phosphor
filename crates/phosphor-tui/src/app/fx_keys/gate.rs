//! Keys → the gate's panel: how each control moves, the `sound` row, the
//! key row that picks what opens it, and listen.
//!
//! The panel answers to the house grammar `fx_keys` holds once; Enter on
//! the key row opens the list of tracks (the compressor's source row's
//! manners) and on listen throws the switch, as the limiter's listen row
//! does. The thresholds move a decibel a press, the times geometrically,
//! the key filter a semitone a press and an octave a stride.

use super::*;

use crate::ui::fx::{gate_row_live, gate_why_not, gate_listening, GATE_ROWS, GATE_ROW_KEY, GATE_ROW_LISTEN};
use phosphor_app::sidechain::KeyAt;
use phosphor_dsp::fx::gate::{
    natural_param, recall, LOOKAHEADS_MS, PARAM_ATTACK, PARAM_FLIP, PARAM_HIGH_PASS, PARAM_HOLD, PARAM_LOOKAHEAD,
    PARAM_LOW_PASS, PARAM_RANGE, PARAM_RELEASE, PARAM_RETURN, PARAM_SOUND, PARAM_THRESHOLD, SOUNDS,
};
use phosphor_dsp::fx::limiter::{LISTEN_OFF, LISTEN_WATCHED};

/// A semitone, as a ratio: the key filter's step.
const SEMITONE: f32 = 1.059_463_1;

impl App {
    /// One key on the gate's panel.
    pub(super) fn handle_gate_panel_keys(&mut self, key: crossterm::event::KeyEvent) {
        let row = self.nav.clip_view.fx.band.min(GATE_ROWS - 1);
        match key.code {
            KeyCode::Enter if row == GATE_ROW_KEY => {
                if self.gate_row_turns(row) {
                    self.open_side_picker();
                }
            }
            KeyCode::Enter if row == GATE_ROW_LISTEN => {
                let on = !self.listener_here().is_some_and(gate_listening);
                self.gate_listen(on);
            }
            _ => self.handle_knob_panel_keys(key, GATE_ROWS, Self::adjust_gate_control),
        }
    }

    /// Whether the open gate's row `row` turns, saying why when not.
    fn gate_row_turns(&mut self, row: usize) -> bool {
        if gate_row_live(&self.nav, row) {
            return true;
        }
        let why = gate_why_not(&self.nav);
        self.flash(why);
        false
    }

    /// Have the speakers play what the open gate hears, or the gate again.
    /// Never a control: the panel's watch lets go of it when the panel
    /// goes, and a bypassed gate has nothing to hear.
    fn gate_listen(&mut self, on: bool) {
        let Some(slot) = self.listener_here() else { return };
        if slot.bypass && on {
            return self.flash("bypassed \u{00b7} nothing to listen to");
        }
        if self.set_recorder.recording().is_some() && on {
            return self.flash("recording the set \u{00b7} listening in would be in the file");
        }
        let Some(meter) = slot.gr.clone() else { return };
        meter.set_monitor(if on { phosphor_app::fx::gate::LISTEN } else { LISTEN_OFF } | LISTEN_WATCHED);
        self.listen_watch = Some(meter);
        self.flash(if on { "listen: the key alone \u{00b7} leaving the panel puts it back" } else { "listen off \u{00b7} the gate as it renders" });
    }

    /// Turn the gate row under the cursor.
    pub(super) fn adjust_gate_control(&mut self, delta: i32, coarse: bool) {
        let row = self.nav.clip_view.fx.band.min(GATE_ROWS - 1);
        if !self.gate_row_turns(row) {
            return;
        }
        match row {
            GATE_ROW_KEY => {
                if let Some(at) = KeyAt::panel(&self.nav) {
                    self.step_slot_key(at, delta);
                }
                return;
            }
            GATE_ROW_LISTEN => return self.gate_listen(delta > 0),
            _ => {}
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
            PARAM_LOOKAHEAD => step_list(current, delta, LOOKAHEADS_MS.len()),
            PARAM_FLIP => f32::from(delta > 0),
            PARAM_THRESHOLD | PARAM_RANGE => stride(1.0, 6.0),
            PARAM_RETURN => stride(0.5, 3.0),
            PARAM_ATTACK | PARAM_RELEASE => geometric(1.15, 2.0),
            // A millisecond a press where holds are short, five past 20 ms;
            // twenty a stride. Whole milliseconds from zero up, so the
            // readout never shows a tail.
            PARAM_HOLD if current < 20.0 || (current == 20.0 && delta < 0) => stride(1.0, 20.0),
            PARAM_HOLD => stride(5.0, 20.0),
            PARAM_HIGH_PASS | PARAM_LOW_PASS => geometric(SEMITONE, 2.0).round(),
            _ => stride(1.0, 10.0),
        };
        let next = next.clamp(info.min, info.max);
        if next == current {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, row, next);
        if row == PARAM_SOUND {
            self.recall_gate_sound(slot, next as usize);
        }
    }

    /// Write a sound's whole setting, on both sides.
    fn recall_gate_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        self.flash(format!("sound: {}", SOUNDS[index].name));
    }
}
