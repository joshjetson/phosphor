//! Time Processor 1, wearing the insert layer's trait.
//!
//! The adapter and nothing else, for the reason the others give:
//! [`phosphor_dsp::fx::time_processor::TimeProcessor`] is the processor,
//! the trait lives in `phosphor-core`, and this crate is where the two
//! meet. It reads the song's position from the context, so a synced sweep
//! follows the song and a render sweeps as playback did.
//!
//! | index | control | unit | travel |
//! |---|---|---|---|
//! | 0 | `sound` | — | a place in `SOUNDS` |
//! | 1, 2 | `delay A`, `delay B` | ms | 0.5 .. 50 |
//! | 3, 4 | `depth A`, `depth B` | % | 0 .. 100 |
//! | 5 | `wave` | — | a place in `Wave::ALL` |
//! | 6 | `rate` | Hz | 0.02 .. 20 |
//! | 7 | `sync` | — | 0 or 1 |
//! | 8 | `div` | — | a place in the division list |
//! | 9 | `sweep B` | — | 0 same, 1 inverted |
//! | 10, 11 | `phase A`, `phase B` | — | 0 normal, 1 inverted |
//! | 12 | `route` | — | a place in `Route::ALL` |
//! | 13 | `feedbk` | % | 0 .. 105 |
//! | 14 | `balance` | % | −100 (A) .. +100 (B) |
//! | 15 | `spread` | % | 0 .. 100 |
//! | 16 | `mix` | % | 0 .. 100 |
//! | 17 | `input` | dB | −18 .. +12 |
//! | 18 | `output` | dB | −24 .. +12 |

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_dsp::fx::time_processor::{TimeProcessor as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A time processor in an insert slot.
pub struct TimeProcessor(Core);

impl TimeProcessor {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::TimeProcessor`] answers `key()` with.
    pub const NAME: &'static str = "time-processor-1";

    #[must_use]
    pub fn new() -> Self {
        Self(Core::new(DESIGN_RATE))
    }
}

impl Default for TimeProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for TimeProcessor {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved processor
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.0.set_sample_rate(sample_rate);
        self.0.snap();
        self.0.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        self.0.process(left, right, &ctx.transport);
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::TimeProcessor, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.0.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.0.set_param_natural(index, value);
    }

    /// **Zero.** The lines take their kernel's reach out of the delay they
    /// are asked for, and the dry path is the input untouched; the
    /// oversampler and the fixed filters leave the wet 30 to 70 µs later
    /// than the delay set, as measured, which is nothing a mixer should
    /// shift every other track by.
    fn latency(&self) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::fx::time_processor::{
        default_natural_params, recall, PARAM_DELAY_A, PARAM_FEEDBACK, PARAM_MIX, PARAM_SYNC, SOUNDS,
    };

    const FS: f64 = 44_100.0;

    fn installed() -> TimeProcessor {
        let mut fx = TimeProcessor::new();
        fx.init(FS, 512);
        fx
    }

    /// The name is the session's key; if the two ever differ a saved chain
    /// loads as nothing.
    #[test]
    fn the_name_is_the_session_key() {
        assert_eq!(TimeProcessor::new().name(), TimeProcessor::NAME);
        assert_eq!(TimeProcessor::NAME, crate::state::FxType::TimeProcessor.key());
    }

    /// The controls are the processor's own, in its order, with its
    /// defaults, and it reports no latency and wants no key.
    #[test]
    fn it_declares_the_processors_own_controls() {
        let fx = installed();
        assert_eq!(fx.parameter_count(), PARAM_COUNT);
        assert!(fx.parameter_info(PARAM_COUNT).is_none());
        assert!(!fx.wants_key());
        assert_eq!(fx.latency(), 0);
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
        let info = fx.parameter_info(PARAM_DELAY_A).unwrap();
        assert_eq!((info.name, info.unit, info.default), ("delay A", "ms", 7.0));
    }

    /// Every sound written back in index order restores the instance, which
    /// is the session load path.
    #[test]
    fn every_sound_round_trips_in_index_order() {
        for index in 0..SOUNDS.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = TimeProcessor::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(FS, 512);
            let read_back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, read_back, "sound {index}");
        }
    }

    /// The song's position reaches the processor: a synced sweep with the
    /// song playing renders differently from the same sweep stopped.
    #[test]
    fn it_reads_the_song_from_the_context() {
        let ctx_of = |playing: bool| {
            let mut ctx = FxContext::bare(FS as f32);
            ctx.transport.playing = playing;
            ctx.transport.beats = 1.5;
            ctx.transport.seconds = 0.75;
            ctx
        };
        let render = |playing: bool| {
            let mut fx = TimeProcessor::new();
            fx.set_parameter(PARAM_SYNC, 1.0);
            fx.set_parameter(PARAM_MIX, 100.0);
            fx.init(FS, 512);
            let mut left: Vec<f32> = (0..8192).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
            let mut right = left.clone();
            fx.process(&mut left, &mut right, &ctx_of(playing));
            left
        };
        assert_ne!(render(true), render(false));
    }

    /// Reset drops the tail and keeps the controls.
    #[test]
    fn reset_drops_the_tail_and_keeps_the_controls() {
        let mut fx = installed();
        fx.set_parameter(PARAM_FEEDBACK, 90.0);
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
