//! The saturator, wearing the insert layer's trait.
//!
//! The adapter and nothing else, as the others are:
//! [`phosphor_dsp::fx::saturator::Saturator`] is the saturator, the trait
//! lives in `phosphor-core`, and this crate is where the two meet. It
//! publishes one thing for the panel through its meter, a store a block:
//! how far into its curve the drive is pushing the sound, with the
//! compressor's own visual release.
//!
//! The controls are the saturator's (see
//! `phosphor_dsp::fx::saturator::params`); the session stores them in their
//! natural units.

use std::sync::Arc;

use phosphor_core::fx::{Effect, FxContext, FxParamInfo, GrBallistics, GrMeter};
use phosphor_dsp::fx::saturator::{Saturator as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A saturator in an insert slot, and the meter its panel reads.
pub struct Saturator {
    core: Core,
    ballistics: GrBallistics,
    meter: Arc<GrMeter>,
}

impl Saturator {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Saturator`] answers `key()` with.
    pub const NAME: &'static str = "saturator";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), ballistics: GrBallistics::new(), meter: Arc::new(GrMeter::new()) }
    }

    /// The block's heat out through the meter, a block run or rested alike,
    /// so its release keeps time.
    fn publish(&mut self, frames: usize, ctx: &FxContext<'_>) {
        self.ballistics.publish_level(&self.meter, self.core.take_heat_db(), frames, ctx.sample_rate);
    }
}

impl Default for Saturator {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Saturator {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.ballistics.reset();
        self.meter.reset();
    }

    /// The heat goes out through the meter every block, silent ones
    /// included, so its release keeps time.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        let frames = left.len().min(right.len());
        self.core.process(left, right);
        self.publish(frames, ctx);
    }

    /// Every halfband and filter empty, the curve sitting still at its bias.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.core.at_rest()
    }

    fn rest(&mut self, frames: usize, ctx: &FxContext<'_>) {
        self.core.rest(frames);
        self.publish(frames, ctx);
    }

    fn reset(&mut self) {
        self.core.reset();
        self.ballistics.reset();
        self.meter.reset();
    }

    fn gr_meter(&self) -> Option<Arc<GrMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Saturator, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }

    /// The same at every setting and rate, and the same number
    /// [`super::latency_of`] gives the mixer without asking this thread.
    fn latency(&self) -> usize {
        phosphor_dsp::fx::saturator::LATENCY
    }

    fn bypass_inside(&mut self, bypassed: bool) -> bool {
        self.core.set_bypassed(bypassed);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;
    use phosphor_dsp::fx::saturator::{default_natural_params, recall, PARAM_DRIVE, SOUNDS};

    #[test]
    fn it_is_registered_under_its_own_name() {
        assert_eq!(Saturator::NAME, FxType::Saturator.key());
        let fx = Saturator::new();
        assert!(!fx.wants_key());
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
    }

    /// **The latency the mixer plans from is the latency the effect
    /// reports**, at every rate and every sound, crush and all: nothing a
    /// control does moves it, so the mix never re-plans.
    #[test]
    fn the_planned_latency_is_the_reported_one() {
        for rate in [44_100u32, 48_000, 96_000] {
            for index in 0..SOUNDS.len() {
                let mut fx = Saturator::new();
                let mut params = default_natural_params().to_vec();
                recall(index, &mut params);
                for (control, &value) in params.iter().enumerate() {
                    fx.set_parameter(control, value);
                }
                fx.init(f64::from(rate), 512);
                let planned = super::super::latency_of(FxType::Saturator, &super::super::params_of(&fx), rate);
                assert_eq!((planned, super::super::reach_of(FxType::Saturator, rate)), (fx.latency(), fx.latency()), "sound {index} at {rate}");
                assert!(planned > 0);
            }
        }
    }

    /// Every sound written back in index order restores the instance.
    #[test]
    fn every_sound_round_trips_in_index_order() {
        for index in 0..SOUNDS.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = Saturator::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(48_000.0, 512);
            let back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, back, "sound {index}");
        }
    }

    /// The meter carries the heat: more drive, hotter.
    #[test]
    fn the_meter_reads_the_heat() {
        let heat = |drive: f32| {
            let mut fx = Saturator::new();
            fx.set_parameter(PARAM_DRIVE, drive);
            fx.init(48_000.0, 512);
            let mut l: Vec<f32> = (0..2048).map(|i| (i as f32 * 0.05).sin() * 0.25).collect();
            let mut r = l.clone();
            fx.process(&mut l, &mut r, &FxContext::bare(48_000.0));
            fx.gr_meter().unwrap().input_db().expect("a reading")
        };
        let (cool, hot) = (heat(0.0), heat(24.0));
        assert!((cool + 12.0).abs() < 0.5 && (hot - 12.0).abs() < 0.5, "{cool} {hot}");
    }
}
