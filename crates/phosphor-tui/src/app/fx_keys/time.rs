//! Keys → the time processor's panel: how each knob moves, and the `sound`
//! row that recalls a whole setting.
//!
//! The panel is a column of knobs and answers to the same keys as the
//! reverb's, the delay's and the tape's — `fx_keys` holds that grammar once.
//! What is here is the step each control takes. The delays and the rate
//! walk tables of clean values rather than ratios, so that A and B always
//! land on exactly the same value from wherever they start — through-zero
//! is two delays that are *equal*, and a ratio from two starting points
//! never quite meets.

use super::*;

use phosphor_dsp::fx::time_processor::{
    natural_param, recall, uses, Route, Wave, PARAM_BALANCE, PARAM_DELAY_A, PARAM_DELAY_B, PARAM_DIVISION,
    PARAM_INPUT_DB, PARAM_OUTPUT_DB, PARAM_PHASE_A, PARAM_PHASE_B, PARAM_RATE, PARAM_ROUTE, PARAM_SOUND, PARAM_SWEEP_B,
    PARAM_SYNC, PARAM_WAVE, SOUNDS,
};
use phosphor_dsp::wavetable::lfo::DIVISIONS;

/// The delays' steps: up to each bound, the step that reads cleanly there.
const DELAY_STEPS: &[(f64, f64)] = &[(1.0, 0.02), (2.0, 0.05), (10.0, 0.1), (20.0, 0.2), (50.0, 0.5)];
/// The sweep rate's steps, the same way.
const RATE_STEPS: &[(f64, f64)] = &[(0.1, 0.01), (1.0, 0.05), (5.0, 0.1), (20.0, 0.5)];
/// Presses a stride is worth on a table.
const STRIDE: i32 = 10;

impl App {
    /// Turn the time processor control under the cursor.
    pub(super) fn adjust_time_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(info) = natural_param(control) else { return };
        let Some(params) = self.fx_params() else { return };
        if !uses(params, control) {
            let why = crate::ui::fx::time_why_not(control);
            self.status_message = Some((why.into(), std::time::Instant::now()));
            return;
        }
        let current = params.get(control).copied().unwrap_or(info.default);
        let presses = if coarse { delta * STRIDE } else { delta };
        let next = match control {
            PARAM_SOUND => step_list(current, delta, SOUNDS.len()),
            PARAM_WAVE => step_list(current, delta, Wave::ALL.len()),
            PARAM_ROUTE => step_list(current, delta, Route::ALL.len()),
            PARAM_DIVISION => step_list(current, delta, DIVISIONS.len()),
            // The switches turn rather than toggle: right is the second
            // position, as on every other switch on a panel.
            PARAM_SYNC | PARAM_SWEEP_B | PARAM_PHASE_A | PARAM_PHASE_B => f32::from(delta > 0),
            PARAM_DELAY_A | PARAM_DELAY_B => table_step(current, presses, DELAY_STEPS),
            PARAM_RATE => table_step(current, presses, RATE_STEPS),
            PARAM_INPUT_DB | PARAM_OUTPUT_DB => current + delta as f32 * if coarse { GAIN_COARSE } else { GAIN_FINE },
            _ => current + presses as f32,
        };
        let next = next.clamp(info.min, info.max);
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, control, next);
        if control == PARAM_SOUND && next != current {
            self.recall_time_sound(slot, next as usize);
        } else if control == PARAM_BALANCE && next == 0.0 && current != 0.0 {
            self.status_message = Some(("balance: centre, A and B level".into(), std::time::Instant::now()));
        }
    }

    /// Write a sound's whole setting, on both sides: every control but the
    /// gains, which are the player's. Done here rather than inside the
    /// effect, as the compressor's characters are, so one `set_parameter`
    /// is always one control and a session load cannot depend on order.
    fn recall_time_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        for (control, (&now, &was)) in params.iter().zip(&before).enumerate() {
            if now != was {
                self.set_fx_param_here(slot, control, now);
            }
        }
        // Every sound sweeps at a rate of its own, so a recall turns sync
        // off: a sound recalled under the player's tempo would not be the
        // sound its name promises.
        self.status_message = Some((format!("sound: {}", SOUNDS[index].name), std::time::Instant::now()));
    }
}

/// A value moved `presses` steps along a table of clean values: within each
/// band the step that reads cleanly there, every value on its band's grid.
fn table_step(value: f32, presses: i32, table: &[(f64, f64)]) -> f32 {
    // In f64, landing on a whole number of decimal steps, so a value comes
    // back as the nearest f32 to the decimal it reads as — the same bits
    // whichever way it was reached.
    let mut v = f64::from(value);
    for _ in 0..presses.unsigned_abs() {
        // Going up, the band this value is below the top of; going down, the
        // band the value just under it is in.
        let probe = if presses > 0 { v } else { v - 1.0e-4 };
        let step = table.iter().find(|&&(upto, _)| probe < upto).map_or(table[table.len() - 1].1, |&(_, s)| s);
        let moved = if presses > 0 { v + step } else { v - step };
        v = (moved / step).round() * step;
    }
    v as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables land on clean values from anywhere, both ways, and A and B
    /// meet: two delays stepped to the same place are exactly equal.
    #[test]
    fn the_tables_step_on_clean_values() {
        assert_eq!(table_step(7.0, 1, DELAY_STEPS), 7.1);
        assert_eq!(table_step(1.0, -1, DELAY_STEPS), 0.98);
        assert_eq!(table_step(2.0, 1, DELAY_STEPS), 2.1);
        assert_eq!(table_step(20.0, 1, DELAY_STEPS), 20.5);
        assert_eq!(table_step(0.35, 1, RATE_STEPS), 0.4);
        let mut b = 11.0f32;
        while b > 7.0 {
            b = table_step(b, -1, DELAY_STEPS);
        }
        assert_eq!(b, 7.0, "B walked down onto A exactly");
        assert_eq!(table_step(0.5, 10, DELAY_STEPS), 0.7);
    }
}
