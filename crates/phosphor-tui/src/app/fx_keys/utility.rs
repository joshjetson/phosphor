//! Keys → the utility's panel: how each control moves.
//!
//! The panel answers to the house grammar `fx_keys` holds once: a column of
//! knobs, `j`/`k` pick and `h`/`l` turn. The gain moves in the house's gain
//! steps, the pan and the width five percent a press and twenty-five a
//! stride, the bass corner a semitone a press and an octave a stride.

use super::*;

use phosphor_dsp::fx::utility::{
    natural_param, uses, Channels, Law, PARAM_BASS_HZ, PARAM_BASS_MONO, PARAM_CHANNELS, PARAM_DC, PARAM_GAIN,
    PARAM_INVERT_LEFT, PARAM_INVERT_RIGHT, PARAM_LAW, PARAM_PAN, PARAM_WIDTH,
};

/// A semitone, as a ratio: the bass corner's step.
const SEMITONE: f32 = 1.059_463_1;

impl App {
    /// Turn the utility control under the cursor.
    pub(super) fn adjust_utility_control(&mut self, delta: i32, coarse: bool) {
        let Some(row) = self.fx_param_here() else { return };
        let Some(info) = natural_param(row) else { return };
        let Some(params) = self.fx_params() else { return };
        if !uses(params, row) {
            return self.flash(crate::ui::fx::utility_why_not());
        }
        let current = params.get(row).copied().unwrap_or(info.default);
        let stride = |fine: f32, big: f32| current + delta as f32 * if coarse { big } else { fine };
        let next = match row {
            PARAM_LAW => step_list(current, delta, Law::ALL.len()),
            PARAM_CHANNELS => step_list(current, delta, Channels::ALL.len()),
            // A switch turns rather than toggles: right is the second
            // position, as on every other switch on a panel.
            PARAM_BASS_MONO | PARAM_INVERT_LEFT | PARAM_INVERT_RIGHT | PARAM_DC => f32::from(delta > 0),
            PARAM_GAIN => stride(GAIN_FINE, GAIN_COARSE),
            PARAM_PAN | PARAM_WIDTH => stride(5.0, 25.0),
            PARAM_BASS_HZ => if delta > 0 { current * if coarse { 2.0 } else { SEMITONE } } else { current / if coarse { 2.0 } else { SEMITONE } }.round(),
            _ => stride(1.0, 10.0),
        };
        let next = next.clamp(info.min, info.max);
        if next == current {
            return;
        }
        let slot = self.nav.clip_view.fx.slot.unwrap_or(0);
        self.set_fx_param_here(slot, row, next);
    }
}
