//! The filter, wearing the insert layer's trait.
//!
//! The adapter and nothing else, as the others are:
//! [`phosphor_dsp::fx::filter::Filter`] is the filter, the trait lives in
//! `phosphor-core`, and this crate is where the two meet. It reads the
//! song's position from the context, so a synced LFO wobbles on the beat in
//! an export as it did in playback, and it hands the follower the slot's
//! key when one is set — the kick opening a pad.
//!
//! The controls are the filter's (see `phosphor_dsp::fx::filter::params`);
//! the session stores them in their natural units.
//!
//! It publishes two things for the panel through its meter, a store each a
//! block: where the corner is now, as a place along the cutoff's travel,
//! and the follower's level in dB.

use std::sync::Arc;

use phosphor_core::fx::{Effect, FxContext, FxParamInfo, GrMeter};
use phosphor_dsp::fx::filter::{Filter as Core, CUTOFF_MAX_HZ, CUTOFF_MIN_HZ, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// The follower's window, in dB, as its envelope reads: 0 at the bottom of
/// it, 1 at full scale.
const ENVELOPE_DB: f32 = 48.0;

/// Where a corner of `hz` sits along the cutoff's travel, 0 to 1, evenly in
/// octaves: what the panel's live dot is drawn at.
#[must_use]
pub fn cutoff_position(hz: f64) -> f32 {
    let (lo, hi) = (f64::from(CUTOFF_MIN_HZ), f64::from(CUTOFF_MAX_HZ));
    ((hz.max(lo) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0) as f32
}

/// The corner a place along the cutoff's travel names — the inverse of
/// [`cutoff_position`].
#[must_use]
pub fn cutoff_at(position: f32) -> f64 {
    let (lo, hi) = (f64::from(CUTOFF_MIN_HZ), f64::from(CUTOFF_MAX_HZ));
    lo * (hi / lo).powf(f64::from(position.clamp(0.0, 1.0)))
}

/// A filter in an insert slot, and the meter its panel reads.
pub struct Filter {
    core: Core,
    meter: Arc<GrMeter>,
}

impl Filter {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Filter`] answers `key()` with.
    pub const NAME: &'static str = "filter";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), meter: Arc::new(GrMeter::new()) }
    }

    /// The block's corner and follower level, for the panel: the same
    /// stores whether the block ran or rested.
    fn publish(&self) {
        let reading = self.core.reading();
        self.meter.publish_position(cutoff_position(reading.cutoff_hz));
        self.meter.publish_input((reading.envelope as f32 - 1.0) * ENVELOPE_DB);
    }
}

impl Default for Filter {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Filter {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved filter
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.meter.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        self.core.process(left, right, &ctx.transport, ctx.key);
        self.publish();
    }

    /// Every filter and halfband empty: the LFO and the follower may still
    /// be moving the corner, and `rest` moves them.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.core.is_silent()
    }

    fn rest(&mut self, frames: usize, ctx: &FxContext<'_>) {
        self.core.rest(frames, &ctx.transport);
        self.publish();
    }

    fn reset(&mut self) {
        self.core.reset();
        self.meter.reset();
    }

    /// The follower hears the slot's key when one is set.
    fn wants_key(&self) -> bool {
        true
    }

    fn gr_meter(&self) -> Option<Arc<GrMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Filter, index)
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
    use phosphor_dsp::fx::filter::{default_natural_params, recall, PARAM_CUTOFF, PARAM_ENV_AMOUNT, SOUNDS};

    #[test]
    fn it_is_registered_under_its_own_name() {
        assert_eq!(Filter::NAME, FxType::Filter.key());
        let fx = Filter::new();
        assert!(fx.wants_key());
        assert_eq!(fx.latency(), 0);
        assert_eq!(fx.parameter_count(), PARAM_COUNT);
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
    }

    /// Every sound written back in index order restores the instance, which
    /// is the session load path.
    #[test]
    fn every_sound_round_trips_in_index_order() {
        for index in 0..SOUNDS.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = Filter::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(48_000.0, 512);
            let back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, back, "sound {index}");
        }
    }

    /// The key reaches the follower and the meter carries the corner: a
    /// loud key opens a shut filter, and the panel's dot moves with it.
    #[test]
    fn the_key_opens_it_and_the_meter_says_where() {
        let mut fx = Filter::new();
        fx.set_parameter(PARAM_CUTOFF, 100.0);
        fx.set_parameter(PARAM_ENV_AMOUNT, 6.0);
        fx.init(48_000.0, 512);
        let meter = fx.gr_meter().unwrap();
        let key = vec![0.9f32; 512];
        let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        fx.process(&mut l, &mut r, &FxContext::bare(48_000.0));
        let shut = meter.position().unwrap();
        for _ in 0..8 {
            fx.process(&mut l, &mut r, &FxContext { key: Some((&key, &key)), ..FxContext::bare(48_000.0) });
        }
        let open = meter.position().unwrap();
        assert!((cutoff_at(shut) - 100.0).abs() < 1.0, "{}", cutoff_at(shut));
        assert!(open > shut + 0.4, "the key moved the dot from {shut} to only {open}");
        assert!(meter.input_db().unwrap() > -2.0);
    }
}
