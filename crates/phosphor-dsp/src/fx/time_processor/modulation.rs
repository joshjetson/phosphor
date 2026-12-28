//! The modulator: one sweep for both lines, the control voltage it makes,
//! and where in its cycle it is.
//!
//! # Linear in the delay, as the hardware was
//!
//! The unit summed the delay knob and the sweep into one control voltage
//! and turned it into a clock through a reciprocal, so the *delay* is
//! linear in the voltage. A triangle therefore moves the delay at a steady
//! rate, and a steady rate of change of delay is a steady pitch: the
//! triangle's pitch is a square, up a fixed amount on the way down and down
//! on the way up. When knob and sweep together pass an end of the range the
//! voltage clamps there — the hardware's limit lights — and
//! [`sweep_ms`] tells the panel when that is happening.
//!
//! The exponential shape is the triangle with the delay moving evenly in
//! octaves instead: a full sweep covers 100:1, so the notches of a flange
//! travel at an even pace across the band rather than racing at the top.
//!
//! # Where in its cycle
//!
//! While the song plays the sweep is seated on the song's position when the
//! song starts, and again whenever the position jumps — a locate, a loop —
//! so a render from a bar sweeps as playback from that bar did. Between
//! those it integrates sample by sample, which is what keeps a render the
//! same render whatever blocks it is cut into. Stopped, it runs free.

use phosphor_plugin::TransportInfo;

use crate::glide::Smoother;
use crate::wavetable::lfo::DIVISIONS;

use super::params::*;

/// How far a full depth reaches either side of the delay knob, in
/// milliseconds: half the range, so full depth from the middle sweeps it
/// end to end.
const HALF_SPAN_MS: f64 = 0.5 * (LONGEST_MS as f64 - SHORTEST_MS as f64);
/// The exponential shape's range at full depth: 100:1, a little past the
/// hardware's 70:1 sweep — as its natural log, so a sample costs one `exp`
/// rather than a `powf`.
const LN_EXP_SPAN: f64 = 4.605_170_185_988_092;
/// The hardware's control-voltage filter: a square sweep slews over half a
/// millisecond, and the bucket brigade turns what is left into a glide.
const SLEW_SECONDS: f64 = 0.000_5;
/// How long a change of shape or of B's direction takes to cross over.
const CROSS_SECONDS: f64 = 0.020;
/// How far the song's position may differ from where the sweep expected
/// it before the sweep is seated on it again: a locate, not a rounding.
const JUMP_SECONDS: f64 = 0.001;

/// The delay, in milliseconds and before the range's clamp, that `wave` at
/// `level` (−1 to 1) asks of a line set to `centre` at `depth` (0 to 1).
/// One formula for the sound and for the panel's readout.
#[must_use]
fn delay_cv(wave: Wave, centre: f64, depth: f64, level: f64) -> f64 {
    match wave {
        Wave::Exp => centre * (LN_EXP_SPAN * 0.5 * depth * level).exp(),
        _ => depth.mul_add(HALF_SPAN_MS * level, centre),
    }
}

/// What a line's sweep covers, in milliseconds after the clamp, and
/// whether it is held at the bottom or the top of the range — the
/// hardware's limit lights. `line` is 0 for A and 1 for B.
#[must_use]
pub fn sweep_ms(params: &[f32], line: usize) -> (f32, f32, bool, bool) {
    let at = |index: usize| f64::from(params.get(index).copied().unwrap_or(0.0));
    let (centre, depth) = if line == 0 { (at(PARAM_DELAY_A), at(PARAM_DEPTH_A)) } else { (at(PARAM_DELAY_B), at(PARAM_DEPTH_B)) };
    let wave = wave_of(params);
    let (low, high) = (delay_cv(wave, centre, depth / 100.0, -1.0), delay_cv(wave, centre, depth / 100.0, 1.0));
    let (lo, hi) = (f64::from(SHORTEST_MS), f64::from(LONGEST_MS));
    // A sweep that lands on an end exactly, give or take the last bit of
    // its arithmetic, touches the end rather than being held against it.
    let (held_low, held_high) = (low < lo * (1.0 - 1.0e-9), high > hi * (1.0 + 1.0e-9));
    (low.clamp(lo, hi) as f32, high.clamp(lo, hi) as f32, held_low, held_high)
}

/// Where line `line` is, in milliseconds after the clamp, with the sweep
/// at `phase` of its cycle — for the panel's live dot, from the formula the
/// sound uses (before its half-millisecond slew, which no eye can see).
#[must_use]
pub fn swept_ms(params: &[f32], line: usize, phase: f64) -> f32 {
    let at = |index: usize| f64::from(params.get(index).copied().unwrap_or(0.0));
    let (centre, depth) = if line == 0 { (at(PARAM_DELAY_A), at(PARAM_DEPTH_A)) } else { (at(PARAM_DELAY_B), at(PARAM_DEPTH_B)) };
    let sign = if line == 1 && is_on(params, PARAM_SWEEP_B) { -1.0 } else { 1.0 };
    let wave = wave_of(params);
    let cv = delay_cv(wave, centre, depth / 100.0, sign * level(wave, phase.rem_euclid(1.0)));
    cv.clamp(f64::from(SHORTEST_MS), f64::from(LONGEST_MS)) as f32
}

/// The sweep's level, −1 to 1, at `phase` (0 to 1) of its cycle, the
/// exponential riding the triangle: the instruments' own shapes in their
/// own phase convention (a triangle starts at the bottom, a square high),
/// written out here without their wrap of the phase, which this sweep
/// keeps inside its cycle itself — a `rem_euclid` a sample is a library
/// call the audio thread need not make.
#[inline]
pub(super) fn level(wave: Wave, phase: f64) -> f64 {
    match wave {
        Wave::Sine => (std::f64::consts::TAU * phase).sin(),
        Wave::Triangle | Wave::Exp => {
            if phase < 0.5 {
                4.0 * phase - 1.0
            } else {
                3.0 - 4.0 * phase
            }
        }
        Wave::Square => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        Wave::RampUp => 2.0 * phase - 1.0,
        Wave::RampDown => 1.0 - 2.0 * phase,
    }
}

/// The sweep and the two lines' control voltages.
pub(super) struct Sweep {
    /// Where in its cycle, 0 to 1.
    phase: f64,
    /// Cycles a sample, settled once a block.
    step: f64,
    wave: Wave,
    /// The shape it is crossing over from, and how far across.
    previous: Wave,
    across: f64,
    /// B's direction, +1 with A and −1 against it, ramping through zero.
    direction: Smoother,
    depth: [Smoother; 2],
    /// Each line's control voltage after the slew, in milliseconds.
    cv: [f64; 2],
    slew_a: f64,
    cross_step: f64,
    /// Where the song was expected to be at the start of the next block.
    expected: f64,
    playing: bool,
}

impl Sweep {
    pub(super) fn new() -> Self {
        Self {
            phase: 0.0,
            step: 0.0,
            wave: Wave::Triangle,
            previous: Wave::Triangle,
            across: 1.0,
            direction: Smoother::default(),
            depth: [Smoother::default(); 2],
            cv: [0.0; 2],
            slew_a: 1.0,
            cross_step: 1.0,
            expected: 0.0,
            playing: false,
        }
    }

    pub(super) fn set_rate(&mut self, rate: f64) {
        self.slew_a = 1.0 - (-1.0 / (SLEW_SECONDS * rate)).exp();
        self.cross_step = 1.0 / (CROSS_SECONDS * rate);
    }

    /// Where in its cycle the sweep is, 0 to 1.
    pub(super) fn phase(&self) -> f64 {
        self.phase
    }

    /// Back to the top of the cycle, stopped.
    pub(super) fn reset(&mut self) {
        self.phase = 0.0;
        self.playing = false;
        self.expected = 0.0;
    }

    /// The targets for this block, and where in the cycle the song puts the
    /// sweep. `frames` is how many session samples the block holds.
    pub(super) fn resolve(&mut self, params: &[f32], transport: &TransportInfo, rate: f64, host_rate: f64, frames: usize) {
        let wave = wave_of(params);
        if wave != self.wave {
            self.previous = self.wave;
            self.wave = wave;
            self.across = 0.0;
        }
        self.direction.target = if is_on(params, PARAM_SWEEP_B) { -1.0 } else { 1.0 };
        self.depth[0].target = f64::from(params[PARAM_DEPTH_A]) / 100.0;
        self.depth[1].target = f64::from(params[PARAM_DEPTH_B]) / 100.0;

        // Cycles a second, and where the song says the cycle is.
        let synced = is_on(params, PARAM_SYNC);
        let beats = DIVISIONS[division_of(params)].1;
        let tempo = if transport.tempo_bpm.is_finite() && transport.tempo_bpm > 0.0 { transport.tempo_bpm } else { 120.0 };
        let hz = if synced { tempo / 60.0 / beats } else { f64::from(params[PARAM_RATE]) };
        self.step = hz / rate;
        if transport.playing && (!self.playing || (transport.seconds - self.expected).abs() > JUMP_SECONDS) {
            let cycles = if synced { transport.beats / beats } else { transport.seconds * hz };
            self.phase = cycles.rem_euclid(1.0);
        }
        self.playing = transport.playing;
        self.expected = transport.seconds + frames as f64 / host_rate;
    }

    /// Take every glide to its target, for a session load.
    pub(super) fn snap(&mut self, centre: [f64; 2]) {
        self.across = 1.0;
        self.direction.snap(self.direction.target);
        for d in &mut self.depth {
            d.snap(d.target);
        }
        self.cv = centre;
    }

    /// One sample: each line's delay in milliseconds, inside the range, for
    /// delay knobs at `centre`.
    #[inline]
    pub(super) fn tick(&mut self, centre: [f64; 2], a: f64) -> [f64; 2] {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.across = (self.across + self.cross_step).min(1.0);
        let direction = self.direction.advance_linear(2.0 * self.cross_step);
        let now = level(self.wave, self.phase);
        // The shape being left is only worked out while it is still heard.
        let before = if self.across < 1.0 { level(self.previous, self.phase) } else { now };
        let (lo, hi) = (f64::from(SHORTEST_MS), f64::from(LONGEST_MS));
        let lines = self.depth.iter_mut().zip(&mut self.cv).zip(centre).zip([1.0, direction]);
        for (((depth, slewed), centre), sign) in lines {
            let depth = depth.advance(a);
            let mut cv = delay_cv(self.wave, centre, depth, sign * now);
            if self.across < 1.0 {
                let old = delay_cv(self.previous, centre, depth, sign * before);
                cv = (cv - old).mul_add(self.across, old);
            }
            // `max` then `min`, so a NaN lands on the shortest delay.
            let cv = cv.max(lo).min(hi);
            *slewed = self.slew_a.mul_add(cv - *slewed, *slewed);
        }
        self.cv
    }
}
