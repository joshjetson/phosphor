//! Keys → the saturator's panel: how each control moves and the `sound`
//! row that recalls a whole setting.
//!
//! The panel answers to the house grammar `fx_keys` holds once. What is
//! here is each control's step: decibels in the house's gain steps, the
//! bits a bit at a time (a tenth at a time is what a lane sweeps), the
//! crush's clock by semitones and octaves as a pitch is.

use super::*;

use phosphor_dsp::fx::saturator::{
    natural_param, recall, Mode, PARAM_AUTO, PARAM_BIAS, PARAM_BITS, PARAM_DRIVE, PARAM_MODE, PARAM_OUTPUT, PARAM_RATE,
    PARAM_SOUND, PARAM_TONE, SOUNDS,
};

/// A semitone, as a ratio: the crush clock's step.
const SEMITONE: f32 = 1.059_463_1;

impl App {
    /// Turn the saturator control under the cursor.
    pub(super) fn adjust_saturator_control(&mut self, delta: i32, coarse: bool) {
        let Some(row) = self.fx_param_here() else { return };
        let Some(info) = natural_param(row) else { return };
        let Some(params) = self.fx_params() else { return };
        let current = params.get(row).copied().unwrap_or(info.default);
        let stride = |fine: f32, big: f32| current + delta as f32 * if coarse { big } else { fine };
        let next = match row {
            PARAM_SOUND => step_list(current, delta, SOUNDS.len()),
            PARAM_MODE => step_list(current, delta, Mode::ALL.len()),
            // A switch turns rather than toggles: right is the second
            // position, as on every other switch on a panel.
            PARAM_AUTO => f32::from(delta > 0),
            PARAM_DRIVE | PARAM_OUTPUT => stride(GAIN_FINE, GAIN_COARSE),
            PARAM_TONE => stride(0.5, 2.0),
            PARAM_BIAS => stride(5.0, 25.0),
            PARAM_BITS => stride(1.0, 4.0).round(),
            // A semitone a press, an octave a stride, held to the hertz.
            PARAM_RATE => if delta > 0 { current * if coarse { 2.0 } else { SEMITONE } } else { current / if coarse { 2.0 } else { SEMITONE } }.round(),
            _ => stride(1.0, 10.0),
        };
        let next = next.clamp(info.min, info.max);
        if next == current {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, row, next);
        if row == PARAM_SOUND {
            self.recall_saturator_sound(slot, next as usize);
        }
    }

    /// Write a sound's whole setting, on both sides: every control but the
    /// output, which is the player's.
    fn recall_saturator_sound(&mut self, slot: usize, index: usize) {
        let Some(mut params) = self.fx_params().map(<[f32]>::to_vec) else { return };
        let before = params.clone();
        recall(index, &mut params);
        self.recall_fx_params(slot, crate::app::inserts::changes(&before, &params));
        self.flash(format!("sound: {}", SOUNDS[index].name));
    }
}
