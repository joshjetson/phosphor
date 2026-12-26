//! The Juno-60's slider tapers: panel position to seconds and hertz.

// ── Panel tapers ──
//
// The sliders are not linear in time or frequency, and on this instrument the
// curves were measured rather than guessed. Attack, decay and release below
// are fits to a real Juno-60; the fit and the measurements it came from are in
// the analysis linked at the top of the instrument's module.

/// Attack slider to seconds. Measured: 0 → 1 ms, 2.5 → 30 ms, 5 → 240 ms,
/// 7.5 → 650 ms, 10 → 3.25 s on the instrument's 0-10 scale.
const ATTACK_MIN: f64 = 0.001;
const ATTACK_MAX: f64 = 3.25;
const ATTACK_CURVE: f64 = 5.0;

pub(super) fn attack_seconds(slider: f64) -> f64 {
    let s = slider.clamp(0.0, 1.0);
    ATTACK_MIN + (ATTACK_CURVE * s).exp_m1() / ATTACK_CURVE.exp_m1() * ATTACK_MAX
}

/// Decay and release share one taper. Measured: 0 → 2 ms, 2.5 → 96 ms,
/// 5 → 984 ms, 7.5 → 4.45 s, 10 → 19.8 s. The fit runs to 17.5 s, which is
/// inside the spread of the two runs that were taken at the top of the slider.
const DECAY_MIN: f64 = 0.002;
const DECAY_MAX: f64 = 17.46;
const DECAY_CURVE: f64 = 4.0;

pub(super) fn decay_seconds(slider: f64) -> f64 {
    let s = slider.clamp(0.0, 1.0);
    DECAY_MIN + (DECAY_CURVE * s).exp_m1() / DECAY_CURVE.exp_m1() * s * DECAY_MAX
}

/// Straight-line interpolation into a table measured at the five slider
/// positions the analysis used — 0, 2.5, 5, 7.5 and 10 on the instrument's own
/// scale. Interpolated rather than fitted, because a fit through five points
/// would only be smoothing the measurement.
fn interpolate5(table: &[f64; 5], slider: f64) -> f64 {
    let x = slider.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    let f = x - i as f64;
    table[i] + f * (table[i + 1] - table[i])
}

/// LFO rate slider to Hz. Measured: 0 → 0.3 Hz, 2.5 → 0.85, 5 → 3.39,
/// 7.5 → 11.49, 10 → 22.22, which brackets the 0.3-20 Hz Roland quote.
///
/// This used to be a straight line between the two ends, on the grounds that
/// no measurement of the taper was to hand. There is one — the recordings the
/// rest of the analysis came from — and the taper is nothing like a straight
/// line: the middle of the slider is 3.4 Hz where a straight line puts 10.2.
/// It matters because the factory bank leaves this slider between 0.4 and
/// 0.65 on 38 of its 56 patches, so 38 patches were modulating three times
/// too fast.
const LFO_RATE_HZ: [f64; 5] = [0.3, 0.85, 3.39, 11.49, 22.22];

pub(super) fn lfo_hz(slider: f64) -> f64 {
    interpolate5(&LFO_RATE_HZ, slider)
}

/// LFO delay slider to (silence, fade) seconds.
///
/// Two stages, not one: the measured instrument holds the LFO off entirely and
/// *then* fades it in.
const LFO_DELAY_HOLD: [f64; 5] = [0.0, 0.0639, 0.85, 1.2, 2.786];
const LFO_DELAY_FADE: [f64; 5] = [0.0, 0.053, 0.188, 0.348, 1.0];

pub(super) fn lfo_delay_times(slider: f64) -> (f64, f64) {
    (interpolate5(&LFO_DELAY_HOLD, slider), interpolate5(&LFO_DELAY_FADE, slider))
}

/// Cutoff slider to Hz: 10 Hz to 10 kHz, exponential. This is the one range on
/// the panel with no measurement behind it — Roland do not publish the VCF
/// sweep and the analysis does not cover it.
const CUTOFF_MIN_HZ: f64 = 10.0;
const CUTOFF_DECADES: f64 = 3.0;
/// How many octaves the cutoff slider covers end to end, which is what turns
/// a keyboard-follow amount into a slider offset.
pub(super) const CUTOFF_OCTAVES: f64 = CUTOFF_DECADES * std::f64::consts::LOG2_10;

pub(in crate::juno) fn cutoff_hz(slider: f64) -> f64 {
    CUTOFF_MIN_HZ * 10.0f64.powf(CUTOFF_DECADES * slider.clamp(0.0, 1.0))
}

/// Full LFO-to-pitch is a semitone of vibrato either way.
pub(super) const LFO_PITCH_CENTS: f64 = 100.0;

/// Pulse width swings this far either side of square at full PWM. Past about
/// 0.45 the pulse collapses to nothing at the ends of the sweep.
pub(super) const PW_SWING: f64 = 0.45;
