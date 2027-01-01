//! The channel EQ, wearing the insert layer's trait — the strip's own
//! processing after its inserts (see `MixerCommand::AddChannel`).
//!
//! Here and not beside the filter for the reason [`super::eq`] gives: the
//! trait is the engine's, the EQ is the DSP crate's, and this crate is
//! where the two meet. It is only an adapter: the sound, the smoothing and
//! the sleep while flat are [`ChannelEq`]'s.
//!
//! | index | control | unit | travel |
//! |---|---|---|---|
//! | 0 | EQ in | — | 0 or 1 |
//! | 1 | low cut | — | 0 or 1 |
//! | 2 | low | dB | ±15 |
//! | 3 | mid | dB | ±15 |
//! | 4 | mid frequency | Hz | 100 .. 8 000 |
//! | 5 | high | dB | ±15 |

use phosphor_core::fx::{Effect, FxContext, FxParamInfo};
use phosphor_dsp::fx::channel_eq::{ChannelEq, EqSettings, GAIN_RANGE_DB, MID_DEFAULT_HZ, MID_MAX_HZ, MID_MIN_HZ};

/// The rate it is built at before the mixer starts it at its own: a
/// placeholder, as the insert EQ's.
const DESIGN_RATE: f64 = 48_000.0;

/// The six controls, in the order of [`settings_param`].
const PARAMS: [FxParamInfo; 6] = [
    FxParamInfo { name: "eq in", unit: "", min: 0.0, max: 1.0, default: 1.0 },
    FxParamInfo { name: "low cut", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "low", unit: "dB", min: -GAIN_RANGE_DB, max: GAIN_RANGE_DB, default: 0.0 },
    FxParamInfo { name: "mid", unit: "dB", min: -GAIN_RANGE_DB, max: GAIN_RANGE_DB, default: 0.0 },
    FxParamInfo { name: "mid freq", unit: "Hz", min: MID_MIN_HZ, max: MID_MAX_HZ, default: MID_DEFAULT_HZ },
    FxParamInfo { name: "high", unit: "dB", min: -GAIN_RANGE_DB, max: GAIN_RANGE_DB, default: 0.0 },
];

/// How many controls it has.
pub const PARAM_COUNT: usize = PARAMS.len();

/// Control `index` of `eq`, in its unit — what crosses to the engine.
#[must_use]
pub fn settings_param(eq: &EqSettings, index: usize) -> f32 {
    match index {
        0 => f32::from(u8::from(eq.on)),
        1 => f32::from(u8::from(eq.low_cut)),
        2 => eq.low_db,
        3 => eq.mid_db,
        4 => eq.mid_hz,
        5 => eq.high_db,
        _ => 0.0,
    }
}

/// `eq` with control `index` set to `value`.
fn with_param(mut eq: EqSettings, index: usize, value: f32) -> EqSettings {
    match index {
        0 => eq.on = value >= 0.5,
        1 => eq.low_cut = value >= 0.5,
        2 => eq.low_db = value,
        3 => eq.mid_db = value,
        4 => eq.mid_hz = value,
        5 => eq.high_db = value,
        _ => {}
    }
    eq.clamped()
}

/// A strip's channel EQ, in the engine.
pub struct ChannelEqFx(ChannelEq);

impl ChannelEqFx {
    /// What it is called where an effect is named.
    pub const NAME: &'static str = "channel eq";

    /// One set as `settings`, built off the audio thread.
    #[must_use]
    pub fn new(settings: EqSettings) -> Self {
        let mut eq = ChannelEq::new(DESIGN_RATE);
        eq.set(settings);
        Self(eq)
    }
}

impl Effect for ChannelEqFx {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// Built again at the engine's rate, its settings kept: the strip is
    /// not in the signal yet, so a fresh start is the whole of the job.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        let settings = self.0.settings();
        self.0 = ChannelEq::new(sample_rate);
        self.0.set(settings);
    }

    /// Asleep — flat — it returns at once and touches nothing.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &FxContext<'_>) {
        self.0.process(left, right);
    }

    /// Asleep, or every filter empty: most strips, between the notes.
    fn at_rest(&self, _ctx: &FxContext<'_>) -> bool {
        self.0.is_silent()
    }

    fn rest(&mut self, frames: usize, _ctx: &FxContext<'_>) {
        self.0.rest(frames);
    }

    fn reset(&mut self) {}

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        PARAMS.get(index).copied()
    }

    fn get_parameter(&self, index: usize) -> f32 {
        settings_param(&self.0.settings(), index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        if value.is_finite() {
            let settings = with_param(self.0.settings(), index, value);
            self.0.set(settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every control set through the trait reads back as the settings say,
    /// and the effect is the very samples while flat.
    #[test]
    fn the_controls_round_trip_and_flat_is_the_same_samples() {
        let turned = EqSettings { on: true, low_cut: true, low_db: 3.0, mid_db: -4.5, mid_hz: 2_000.0, high_db: 6.0 };
        let mut fx = ChannelEqFx::new(EqSettings::FLAT);
        fx.init(44_100.0, 256);
        for i in 0..PARAM_COUNT {
            fx.set_parameter(i, settings_param(&turned, i));
        }
        for i in 0..PARAM_COUNT {
            assert_eq!(fx.get_parameter(i), settings_param(&turned, i), "control {i}");
        }
        let mut flat = ChannelEqFx::new(EqSettings::FLAT);
        flat.init(44_100.0, 256);
        let input: Vec<f32> = (0..512).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let (mut l, mut r) = (input.clone(), input.clone());
        let ctx = FxContext { sample_rate: 44_100.0, tempo_bpm: 120.0, playing: false, transport: Default::default(), key: None };
        flat.process(&mut l, &mut r, &ctx);
        assert_eq!(l, input, "a flat channel EQ changed the sound");
    }
}
