//! Vintage Sampler 1, wearing the insert layer's trait.
//!
//! The adapter and nothing else, for the reason the other five give:
//! [`phosphor_dsp::fx::vintage_sampler::VintageSampler`] is the converter
//! path, the trait lives in `phosphor-core`, and this crate is where the two
//! meet. It reads nothing from the context — no tempo, no transport, no
//! sidechain.
//!
//! | index | control | unit | travel |
//! |---|---|---|---|
//! | 0 | `input` | dB | −24 .. +20 |
//! | 1 | `bw` | Hz | 3000 .. 19200 |
//! | 2 | `filter` | — | 0 .. 99, the hardware's own scale |
//! | 3 | `brill` | — | −50 .. +50 |
//! | 4 | `hiss` | dBFS | −90 (off) .. −50 |
//! | 5 | `mono` | — | 0 or 1 |
//! | 6 | `output` | dB | −24 .. +12 |
//! | 7 | `mix` | % | 0 .. 100 |

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_dsp::fx::vintage_sampler::{VintageSampler as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A vintage sampler in an insert slot.
pub struct VintageSampler(Core);

impl VintageSampler {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::VintageSampler`] answers `key()` with.
    pub const NAME: &'static str = "vintage-sampler-1";

    #[must_use]
    pub fn new() -> Self {
        Self(Core::new(DESIGN_RATE))
    }
}

impl Default for VintageSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for VintageSampler {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved sampler
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.0.set_sample_rate(sample_rate);
        self.0.reset();
        self.0.snap();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &FxContext<'_>) {
        self.0.process(left, right);
    }

    /// The hiss asleep or off, and every filter and converter empty.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.0.at_rest()
    }

    fn rest(&mut self, frames: usize, _ctx: &FxContext<'_>) {
        self.0.rest(frames);
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::VintageSampler, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.0.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.0.set_param_natural(index, value);
    }

    /// The converter's kernels and the oversampler: eight samples at every
    /// setting and rate, the same number [`super::latency_of`] gives the
    /// mixer, so a dry copy of the track beside it lines up rather than
    /// combing. The group delay its filters and hold add at the bandwidth
    /// is the tone's, as any low-pass's is, and is not declared: it moves
    /// with a knob, and the mix would re-plan on every turn.
    fn latency(&self) -> usize {
        phosphor_dsp::fx::vintage_sampler::LATENCY
    }

    fn bypass_inside(&mut self, bypassed: bool) -> bool {
        self.0.set_bypassed(bypassed);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::vintage_sampler::{
        default_natural_params, PARAM_BANDWIDTH_HZ, PARAM_BRILLIANCE, PARAM_FILTER,
        PARAM_HISS_DBFS, PARAM_INPUT_DB, PARAM_MIX, PARAM_MONO, PARAM_OUTPUT_DB,
    };

    const FS: f64 = 44_100.0;

    fn installed() -> VintageSampler {
        let mut fx = VintageSampler::new();
        fx.init(FS, 512);
        fx
    }

    /// The name is the session's key; if the two ever differ a saved chain
    /// loads as nothing.
    #[test]
    fn the_name_is_the_session_key() {
        assert_eq!(VintageSampler::new().name(), VintageSampler::NAME);
        assert_eq!(VintageSampler::NAME, crate::state::FxType::VintageSampler.key());
    }

    /// The controls are the sampler's own, in its order, with its defaults.
    #[test]
    fn it_declares_the_samplers_own_controls() {
        let fx = installed();
        assert_eq!(fx.parameter_count(), PARAM_COUNT);
        assert!(fx.parameter_info(PARAM_COUNT).is_none());
        assert!(!fx.wants_key());
        for rate in [44_100u32, 48_000, 96_000] {
            let planned = super::super::latency_of(crate::state::FxType::VintageSampler, &default_natural_params(), rate);
            assert_eq!((planned, super::super::reach_of(crate::state::FxType::VintageSampler, rate)), (fx.latency(), fx.latency()));
        }
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
        let info = fx.parameter_info(PARAM_BANDWIDTH_HZ).unwrap();
        assert_eq!((info.name, info.unit, info.default), ("bw", "Hz", 10_000.0));
        let info = fx.parameter_info(PARAM_HISS_DBFS).unwrap();
        assert_eq!((info.name, info.unit, info.default), ("hiss", "dBFS", -80.0));
    }

    /// A whole vector written back in index order restores the instance,
    /// which is the session load path.
    #[test]
    fn a_parameter_vector_round_trips_in_index_order() {
        let mut source = installed();
        let written = [
            (PARAM_INPUT_DB, 6.5),
            (PARAM_BANDWIDTH_HZ, 7_500.0),
            (PARAM_FILTER, 63.0),
            (PARAM_BRILLIANCE, -20.0),
            (PARAM_HISS_DBFS, -70.0),
            (PARAM_MONO, 1.0),
            (PARAM_OUTPUT_DB, -3.0),
            (PARAM_MIX, 55.0),
        ];
        assert_eq!(written.len(), PARAM_COUNT, "a control was left out of the round trip");
        for (index, value) in written {
            source.set_parameter(index, value);
        }
        let saved: Vec<f32> = (0..PARAM_COUNT).map(|i| source.get_parameter(i)).collect();
        let mut restored = VintageSampler::new();
        for (index, &value) in saved.iter().enumerate() {
            restored.set_parameter(index, value);
        }
        restored.init(FS, 512);
        let read_back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
        assert_eq!(saved, read_back);
        for (index, value) in written {
            assert_eq!(read_back[index], value, "index {index}");
        }
    }

    /// At zero mix the slot is the dry side alone — hiss up, input hot, and
    /// none of it heard: the input at its own level, timed like the wet
    /// (delayed and phase-shifted, so not bit for bit) so that a partial mix
    /// lines up.
    #[test]
    fn at_zero_mix_it_is_the_dry_at_its_own_level() {
        let mut fx = installed();
        fx.set_parameter(PARAM_MIX, 0.0);
        fx.set_parameter(PARAM_INPUT_DB, 20.0);
        fx.set_parameter(PARAM_HISS_DBFS, -50.0);
        fx.init(FS, 512);
        let source: Vec<f32> = (0..8192).map(|i| (i as f32 * 0.021).sin() * 0.6).collect();
        let (mut left, mut right) = (source.clone(), source.clone());
        fx.process(&mut left, &mut right, &FxContext::bare(FS as f32));
        let rms = |x: &[f32]| (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
        for out in [&left, &right] {
            let level = 20.0 * (rms(&out[4096..]) / rms(&source[4096..])).log10();
            assert!(level.abs() < 0.05, "the dry moved by {level:+.3} dB");
            assert!(out.iter().all(|v| v.abs() <= 0.61), "the dry clipped or hissed");
        }
    }

    /// Reset drops the tail and keeps the controls.
    #[test]
    fn reset_drops_the_tail_and_keeps_the_controls() {
        let mut fx = installed();
        fx.set_parameter(PARAM_INPUT_DB, 12.0);
        let ctx = FxContext::bare(FS as f32);
        let mut left: Vec<f32> = (0..8192).map(|i| (i as f32 * 0.05).sin() * 0.9).collect();
        let mut right = left.clone();
        fx.process(&mut left, &mut right, &ctx);
        let before: Vec<f32> = (0..PARAM_COUNT).map(|i| fx.get_parameter(i)).collect();
        fx.reset();
        let (mut left, mut right) = (vec![0.0f32; 512], vec![0.0f32; 512]);
        fx.process(&mut left, &mut right, &ctx);
        assert!(left.iter().chain(&right).all(|&v| v == 0.0), "the tail survived a reset");
        let after: Vec<f32> = (0..PARAM_COUNT).map(|i| fx.get_parameter(i)).collect();
        assert_eq!(before, after);
    }
}
