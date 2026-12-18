//! Keys → the vintage sampler's panel.
//!
//! The panel is a column of knobs and answers to the same keys as the
//! reverb's, the delay's and the tape's — `fx_keys` holds that grammar once.
//! What is here is how each knob moves: in its own unit, by its own step.

use super::fx_keys::{GAIN_COARSE, GAIN_FINE};
use super::*;

use phosphor_dsp::fx::vintage_sampler::{
    natural_param, PARAM_BANDWIDTH_HZ, PARAM_HISS_DBFS, PARAM_INPUT_DB, PARAM_MONO,
    PARAM_OUTPUT_DB,
};

/// How far one press moves the bandwidth, and a stride: 100 Hz is the finest
/// move the clock readout shows, a kilohertz the one a decision is made in.
const BANDWIDTH_FINE: f32 = 100.0;
const BANDWIDTH_COARSE: f32 = 1_000.0;
/// The hiss moves a decibel a press and six with a stride.
const HISS_FINE: f32 = 1.0;
const HISS_COARSE: f32 = 6.0;

impl App {
    /// Turn the vintage sampler control under the cursor.
    ///
    /// Gains move in the EQ's half-decibel steps, the bandwidth in hertz,
    /// the hiss in decibels, the machine's own 0–99 and ±50 scales in whole
    /// points and the mix in percent. The mono switch turns rather than
    /// toggles: right is on, as on every other switch on a panel.
    pub(super) fn adjust_vintage_control(&mut self, delta: i32, coarse: bool) {
        let Some(control) = self.fx_param_here() else { return };
        let Some(info) = natural_param(control) else { return };
        let current = self.fx_params().and_then(|p| p.get(control).copied()).unwrap_or(info.default);
        let step = |fine: f32, stride: f32| delta as f32 * if coarse { stride } else { fine };
        let next = match control {
            PARAM_MONO => f32::from(delta > 0),
            PARAM_INPUT_DB | PARAM_OUTPUT_DB => current + step(GAIN_FINE, GAIN_COARSE),
            PARAM_BANDWIDTH_HZ => current + step(BANDWIDTH_FINE, BANDWIDTH_COARSE),
            PARAM_HISS_DBFS => current + step(HISS_FINE, HISS_COARSE),
            _ => current + step(1.0, 10.0),
        };
        let (track, slot) = (self.nav.track_cursor, self.nav.clip_view.fx.slot.unwrap_or(0));
        self.set_fx_param(track, slot, control, next.clamp(info.min, info.max));
    }
}
