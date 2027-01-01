//! The utility, wearing the insert layer's trait.
//!
//! The adapter and nothing else, as the others are:
//! [`phosphor_dsp::fx::utility::Utility`] is the utility, the trait lives
//! in `phosphor-core`, and this crate is where the two meet. The controls
//! are the utility's (see `phosphor_dsp::fx::utility::params`); the session
//! stores them in their natural units.

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_dsp::fx::utility::{Utility as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A utility in an insert slot.
pub struct Utility {
    core: Core,
}

impl Utility {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Utility`] answers `key()` with.
    pub const NAME: &'static str = "utility";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE) }
    }
}

impl Default for Utility {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Utility {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &FxContext<'_>) {
        self.core.process(left, right);
    }

    /// Its filters empty and no channel inverted.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.core.at_rest()
    }

    fn rest(&mut self, frames: usize, _ctx: &FxContext<'_>) {
        self.core.rest(frames);
    }

    fn reset(&mut self) {
        self.core.reset();
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Utility, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;
    use phosphor_dsp::fx::utility::{default_natural_params, pan_gains, Law};

    #[test]
    fn it_is_registered_under_its_own_name() {
        assert_eq!(Utility::NAME, FxType::Utility.key());
        let fx = Utility::new();
        assert!(!fx.wants_key());
        assert_eq!(fx.latency(), 0);
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
    }

    /// The utility's equal-power law is the track pan's own, which the DSP
    /// crate cannot reach to share: held together here, where both are.
    #[test]
    fn the_equal_power_law_is_the_track_pans() {
        for step in -20..=20 {
            let pan = f64::from(step) / 20.0;
            let (l, r) = pan_gains(pan, Law::EqualPower);
            let (tl, tr) = phosphor_core::fx::pan_gains(pan as f32);
            assert!((l as f32 - tl).abs() < 1.0e-6 && (r as f32 - tr).abs() < 1.0e-6, "at {pan}");
        }
    }

    /// In a slot, a default utility is a wire, to the bit.
    #[test]
    fn in_a_slot_it_is_a_wire() {
        let mut fx = Utility::new();
        fx.init(44_100.0, 256);
        let input: Vec<f32> = (0..256).map(|i| (i as f32 * 0.37).sin() * 0.7).collect();
        let (mut l, mut r) = (input.clone(), input.clone());
        fx.process(&mut l, &mut r, &FxContext::bare(44_100.0));
        assert!(l.iter().zip(&input).all(|(a, b)| a.to_bits() == b.to_bits()));
    }
}
