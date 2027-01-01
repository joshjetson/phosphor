//! The gate, wearing the insert layer's trait.
//!
//! The adapter and nothing else, as the others are:
//! [`phosphor_dsp::fx::gate::Gate`] is the gate, the trait lives in
//! `phosphor-core`, and this crate is where the two meet. It hands the
//! detector the slot's key, declares its lookahead as latency — the same
//! number [`super::latency_of`] gives the mixer from the settings alone —
//! takes its own bypass so a bypassed gate keeps that delay, and listens
//! when the panel asks through the meter's monitor (never a control: a
//! render's gate is built without it).
//!
//! It publishes through its meter, each block: the reduction, with the
//! compressor's own ballistics; the detector's level; and whether it is
//! open, as the meter's position (1 open, 0 shut).

use std::sync::Arc;

use phosphor_core::fx::{Effect, FxContext, FxParamInfo, GrBallistics, GrMeter};
use phosphor_dsp::fx::gate::{Gate as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// What the panel writes to the meter's monitor to hear the key: the
/// limiter's first listening mode's bit, so one watch lets go of both.
pub const LISTEN: u8 = phosphor_dsp::fx::limiter::LISTEN_MATCHED;

/// A gate in an insert slot, and the meter its panel reads.
pub struct Gate {
    core: Core,
    ballistics: GrBallistics,
    meter: Arc<GrMeter>,
}

impl Gate {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Gate`] answers `key()` with.
    pub const NAME: &'static str = "gate";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), ballistics: GrBallistics::new(), meter: Arc::new(GrMeter::new()) }
    }

    /// Whether the panel asks to hear the key: the low two bits, as the
    /// limiter's listening reads them, with the panel's watch bit above.
    fn listen(&mut self) {
        self.core.set_listening(self.meter.monitor() & 3 == LISTEN);
    }

    /// The block's reading out through the meter, run or rested alike.
    fn publish(&mut self, frames: usize, ctx: &FxContext<'_>) {
        let reading = self.core.reading();
        self.ballistics.publish(&self.meter, reading.least_gain, frames, ctx.sample_rate);
        self.meter.publish_input(reading.level_db);
        self.meter.publish_position(f32::from(u8::from(reading.open)));
    }
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Gate {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.ballistics.reset();
        self.meter.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        let frames = left.len().min(right.len());
        self.listen();
        self.core.process(left, right, ctx.key);
        self.publish(frames, ctx);
    }

    /// Shut, hearing nothing, and landed where it rests.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.core.at_rest()
    }

    fn rest(&mut self, frames: usize, ctx: &FxContext<'_>) {
        self.listen();
        self.core.rest(frames);
        self.publish(frames, ctx);
    }

    fn reset(&mut self) {
        self.core.reset();
        self.ballistics.reset();
        self.meter.reset();
    }

    /// The detector hears the slot's key when one is set.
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
        super::param_info(crate::state::FxType::Gate, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }

    /// The lookahead, from the settings it runs at now.
    fn latency(&self) -> usize {
        self.core.latency()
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
    use phosphor_dsp::fx::gate::{default_natural_params, recall, PARAM_LOOKAHEAD, SOUNDS};

    #[test]
    fn it_is_registered_and_reports_its_lookahead() {
        assert_eq!(Gate::NAME, FxType::Gate.key());
        let mut fx = Gate::new();
        assert!(fx.wants_key());
        assert!(fx.bypass_inside(false), "it takes its own bypass");
        for rate in [44_100u32, 48_000, 96_000] {
            for ahead in 0..5 {
                let mut params = default_natural_params().to_vec();
                params[PARAM_LOOKAHEAD] = ahead as f32;
                let mut fx = Gate::new();
                for (i, &v) in params.iter().enumerate() {
                    fx.set_parameter(i, v);
                }
                fx.init(f64::from(rate), 512);
                let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
                fx.process(&mut l, &mut r, &FxContext::bare(rate as f32));
                assert_eq!(fx.latency(), super::super::latency_of(FxType::Gate, &params, rate), "at {rate} Hz, ahead {ahead}");
            }
        }
    }

    /// Every sound written back in index order restores the instance.
    #[test]
    fn every_sound_round_trips_in_index_order() {
        for index in 0..SOUNDS.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = Gate::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(48_000.0, 512);
            let back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, back, "sound {index}");
        }
    }

    /// The monitor turns listening on and off; the meter says open or shut.
    #[test]
    fn the_monitor_listens_and_the_meter_says_open() {
        let mut fx = Gate::new();
        fx.init(48_000.0, 512);
        let meter = fx.gr_meter().unwrap();
        let key = vec![0.5f32; 512];
        let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        meter.set_monitor(LISTEN);
        fx.process(&mut l, &mut r, &FxContext { key: Some((&key, &key)), ..FxContext::bare(48_000.0) });
        assert_eq!(l[511], 0.5, "listening did not play the key");
        assert_eq!(meter.position(), Some(1.0));
        meter.set_monitor(0);
        let (mut l, mut r) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        fx.process(&mut l, &mut r, &FxContext { key: Some((&key, &key)), ..FxContext::bare(48_000.0) });
        assert_eq!(l[511], 0.0);
    }
}
