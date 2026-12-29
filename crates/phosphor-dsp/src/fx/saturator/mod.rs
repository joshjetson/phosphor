//! The saturator: tape, tube, transistor, fuzz and a wavefolder, a crush
//! that stacks with any of them, a tone, and an automatic gain so that
//! louder is never what the drive does.
//!
//! # What it is
//!
//! ```text
//! in ─┬─ ↑4 ─ drive · bias ─ curve (antiderivative-averaged) ─ crush ─ ↓4 ─ dc ─ tone ─ auto gain ─┐
//!     └─ ↑4 ──────────── half-sample mean ─────────────── held back alike ─ ↓4 ──────────────────┴─ mix · output
//! ```
//!
//! * **The curves** ([`shapes`]) run at four times the rate through the
//!   house halfbands, each averaged between samples through its closed-form
//!   integral — antiderivative anti-aliasing — so what folds back is far
//!   quieter than oversampling alone leaves it (`tests::alias` measures
//!   it). `bias` pushes the signal off centre into the curve, for even
//!   harmonics, and the house DC blocker takes the offset that leaves.
//! * **The crush** ([`crush`]) is after the curve and always there: bits and
//!   a clock, each out of the way at the top of its travel.
//! * **The automatic gain** is worked, not guessed: the curve's own level
//!   on a sine at −12 dBFS, at the drive, bias and mode set, worked once
//!   when they move, so a turn of the drive never jumps the level — then
//!   the music's own loudness held to the input's ([`matching`]), since a
//!   curve driven hard makes every input as loud as its rail.
//! * **The dry side of `mix`** ([`channel`]) runs the same halfbands, the
//!   curve's half-sample mean and the crush's delay, so a blend is in time
//!   with itself.
//!
//! A change of mode crosses over in 20 ms. Every knob glides per sample.
//! Zero latency is reported: the halfbands and the crush's kernel hold the
//! sound back about a quarter of a millisecond at 48 kHz, as the vintage
//! sampler's do, too little to shift a mix by, and the dry is held back
//! with it.

mod channel;
mod crush;
mod matching;
mod params;
mod shapes;
mod sounds;
#[cfg(test)]
mod tests;

pub use params::*;
pub use shapes::Mode;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use std::sync::LazyLock;

use crate::clock_kernel::{Kernel, KERNEL};
use crate::dc_block::{DcBlock, OUTPUT_HZ};
use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::level::db_to_gain;
use crate::memo::Memo;
use channel::{Channel, Frame};
use crush::CLOCK_FADE_SECONDS;
use matching::Matching;

/// How long a change of mode takes to cross over.
const CROSS_SECONDS: f64 = 0.020;
/// How many times the session's rate the curve and the crush run at.
const OVERSAMPLE: f64 = 4.0;
/// Where the tone tilts about.
const TILT_HZ: f64 = 1_000.0;
/// The shaper's offset at the top of the bias travel.
const BIAS_MAX: f64 = 0.6;
/// The level the automatic gain is matched at: a sine peaking at −12 dBFS.
const MATCH_PEAK: f64 = 0.251_188_643_150_958;
/// Points a cycle the matching sine is sampled at: past the curves'
/// harmonics that matter, and a moment's work.
const MATCH_POINTS: usize = 64;

/// The level a sine at [`MATCH_PEAK`] comes out of `mode` at, driven by
/// `drive` and offset by `bias`, against its level going in — what the
/// automatic gain divides by.
#[must_use]
pub fn curve_gain(mode: Mode, drive: f64, bias: f64) -> f64 {
    let rest = mode.curve(bias);
    let (mut out, mut inp) = (0.0, 0.0);
    for k in 0..MATCH_POINTS {
        let x = MATCH_PEAK * (std::f64::consts::TAU * k as f64 / MATCH_POINTS as f64).sin();
        // The offset the curve leaves is the DC blocker's, not the ear's.
        let y = mode.curve(drive * x + bias) - rest;
        out += y * y;
        inp += x * x;
    }
    (out / inp).sqrt()
}

/// The curve, the drive's gain and the bias's offset `params` set.
fn shaping(params: &[f32]) -> (Mode, f64, f64) {
    let at = |i: usize| f64::from(params.get(i).copied().or_else(|| natural_param(i).map(|p| p.default)).unwrap_or(0.0));
    (mode_of(params), db_to_gain(at(PARAM_DRIVE)), at(PARAM_BIAS) / 100.0 * BIAS_MAX)
}

/// The curve as `params` set it at the input `t` (full scale ±1), its
/// rest taken off: what a picture of the saturator draws.
#[must_use]
pub fn transfer(params: &[f32], t: f64) -> f64 {
    let (mode, drive, bias) = shaping(params);
    mode.curve(drive.mul_add(t, bias)) - mode.curve(bias)
}

/// What the automatic gain takes off for the curve `params` set, in dB,
/// at the sine it is matched on — before the music's own matching.
#[must_use]
pub fn matched_db(params: &[f32]) -> f64 {
    let (mode, drive, bias) = shaping(params);
    -20.0 * curve_gain(mode, drive, bias).max(1.0e-6).log10()
}

/// The stereo saturator.
pub struct Saturator {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    channels: [Channel; 2],
    matching: Matching,
    kernel: &'static Kernel,
    mode: Mode,
    previous: Mode,
    across: f64,
    cross_step: f64,
    host_a: f64,
    linear_step: f64,
    clock_step: f64,
    dc_pole: f64,
    tilt_gain: f64,
    drive: Smoother,
    bias: Smoother,
    tilt_low: Smoother,
    tilt_high: Smoother,
    /// The sine-matched gain, and how much of the music's own matching is
    /// on (1 with the automatic gain on, 0 off).
    makeup: Smoother,
    auto: Smoother,
    bits: Smoother,
    /// The crush clock's rate, in hertz.
    rate: Smoother,
    /// How far in the crush's clock is, 0 to 1.
    clock: Smoother,
    mix: Smoother,
    output: Smoother,
    dry_running: bool,
    /// The sine-matched gain for the mode, drive and bias it was last
    /// worked for: a few hundred multiplies, only when one of them moves.
    match_gain: Memo<(Mode, u32, u32), f64>,
    /// How far into the curve the loudest sample since the last ask went:
    /// the panel's heat lights.
    heat: f64,
}

impl Saturator {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut saturator = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            channels: [Channel::new(), Channel::new()],
            matching: Matching::new(),
            // The converter's tables, built here, off the audio thread.
            kernel: LazyLock::force(&KERNEL),
            mode: Mode::Tube,
            previous: Mode::Tube,
            across: 1.0,
            cross_step: 1.0,
            host_a: 1.0,
            linear_step: 1.0,
            clock_step: 1.0,
            dc_pole: 1.0,
            tilt_gain: 0.0,
            drive: Smoother::default(),
            bias: Smoother::default(),
            tilt_low: Smoother::default(),
            tilt_high: Smoother::default(),
            makeup: Smoother::default(),
            auto: Smoother::default(),
            bits: Smoother::default(),
            rate: Smoother::default(),
            clock: Smoother::default(),
            mix: Smoother::default(),
            output: Smoother::default(),
            dry_running: false,
            match_gain: Memo::new(),
            heat: 0.0,
        };
        saturator.set_sample_rate(sample_rate);
        saturator
    }

    /// Redesign for a new rate. Allocates nothing.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.linear_step = 1.0 / (SMOOTH_SECONDS * fs);
        self.cross_step = 1.0 / (CROSS_SECONDS * fs);
        self.clock_step = 1.0 / (CLOCK_FADE_SECONDS * fs);
        self.dc_pole = DcBlock::coefficient(OUTPUT_HZ, fs);
        let g = (std::f64::consts::PI * TILT_HZ / fs).tan();
        self.tilt_gain = g / (1.0 + g);
        self.matching.set_rate(fs);
        self.snap();
        self.reset();
    }

    /// Drop every tail, and the music's matching with it.
    pub fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::clear);
        self.matching.clear();
        self.dry_running = false;
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot.
    pub fn snap(&mut self) {
        self.resolve();
        self.previous = self.mode;
        self.across = 1.0;
        let all = [
            &mut self.drive,
            &mut self.bias,
            &mut self.tilt_low,
            &mut self.tilt_high,
            &mut self.makeup,
            &mut self.auto,
            &mut self.bits,
            &mut self.rate,
            &mut self.clock,
            &mut self.mix,
            &mut self.output,
        ];
        for s in all {
            s.snap(s.target);
        }
    }

    /// One control, in its own unit. Real-time safe.
    pub fn set_param_natural(&mut self, index: usize, value: f32) {
        let Some(info) = natural_param(index) else { return };
        if value.is_finite() {
            self.params[index] = value.clamp(info.min, info.max);
        }
    }

    /// A control's current value, in its own unit.
    #[must_use]
    pub fn param_natural(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// How far into its curve the loudest sample since the last ask drove
    /// it, in dB against the curve's knee (unit input) — the panel's heat
    /// lights — and start counting again. Read once a block.
    pub fn take_heat_db(&mut self) -> f32 {
        let heat = std::mem::take(&mut self.heat);
        (20.0 * heat.max(1.0e-9).log10()) as f32
    }

    /// The targets for a block, and a change of mode begun.
    fn resolve(&mut self) {
        let p = self.params.map(f64::from);
        let (mode, drive, bias) = shaping(&self.params);
        if mode != self.mode {
            self.previous = self.mode;
            self.mode = mode;
            self.across = 0.0;
        }
        self.drive.target = drive;
        self.bias.target = bias;
        self.tilt_low.target = db_to_gain(-0.5 * p[PARAM_TONE]);
        self.tilt_high.target = db_to_gain(0.5 * p[PARAM_TONE]);
        let key = (mode, self.params[PARAM_DRIVE].to_bits(), self.params[PARAM_BIAS].to_bits());
        let matched = self.match_gain.get(key, || 1.0 / curve_gain(mode, drive, bias).max(1.0e-6));
        let auto = auto_on(&self.params);
        self.makeup.target = if auto { matched } else { 1.0 };
        self.auto.target = f64::from(u8::from(auto));
        self.bits.target = p[PARAM_BITS];
        // Off, the clock waits at the top of its travel, so turning it on
        // glides down from there rather than up from nothing.
        let clocked = rate_of(&self.params);
        self.rate.target = f64::from(clocked.unwrap_or(RATE_OFF_HZ));
        self.clock.target = f64::from(u8::from(clocked.is_some()));
        self.mix.target = p[PARAM_MIX] / 100.0;
        self.output.target = db_to_gain(p[PARAM_OUTPUT]);
    }

    /// Rewrite one block in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.resolve();
        let dry_wanted = self.mix.target < 1.0 || self.mix.value < 1.0;
        if self.dry_running && !dry_wanted {
            self.channels.iter_mut().for_each(Channel::clear_dry);
        }
        self.dry_running = dry_wanted;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let frame = self.tick([f64::from(*l), f64::from(*r)]);
            *l = frame[0] as f32;
            *r = frame[1] as f32;
        }
    }

    /// The numbers this frame runs on, every glide moved on a sample.
    #[inline]
    fn frame(&mut self) -> Frame {
        let a = self.host_a;
        let (drive, bias) = (self.drive.advance(a), self.bias.advance(a));
        let (low, high) = (self.tilt_low.advance(a), self.tilt_high.advance(a));
        let bits = self.bits.advance(a);
        let rate = self.rate.advance(a);
        self.across = (self.across + self.cross_step).min(1.0);
        let (mode, previous, across) = (self.mode, self.previous, self.across);
        let rest = if across < 1.0 { (mode.curve(bias) - previous.curve(bias)).mul_add(across, previous.curve(bias)) } else { mode.curve(bias) };
        Frame {
            drive,
            bias,
            mode,
            previous,
            across,
            rest,
            step: (rate / (OVERSAMPLE * self.sample_rate)).min(1.0),
            // A word this long is no word: the crush is out of the way, and
            // comes in smoothly as the bits come down.
            steps: (bits < f64::from(BITS_OFF) - 1.0e-3).then(|| (bits - 1.0).exp2()),
            clock: self.clock.advance_linear(self.clock_step),
            kernel: self.kernel,
            dc_pole: self.dc_pole,
            tilt_gain: self.tilt_gain,
            low,
            high,
        }
    }

    /// One frame of both channels.
    #[inline]
    fn tick(&mut self, input: [f64; 2]) -> [f64; 2] {
        let f = self.frame();
        self.heat = self.heat.max(f.drive * input[0].abs().max(input[1].abs()));
        let a = self.host_a;
        let makeup = self.makeup.advance(a);
        let auto = self.auto.advance(a);
        let mix = self.mix.advance_linear(self.linear_step);
        let output = self.output.advance(a);
        let [left, right] = &mut self.channels;
        let wet = [left.wet(input[0], &f) * makeup, right.wet(input[1], &f) * makeup];
        let power = |x: [f64; 2]| x[0] * x[0] + x[1] * x[1];
        let correction = self.matching.tick(power(input), power(wet));
        let correction = auto.mul_add(correction - 1.0, 1.0);
        let mut out = [0.0; 2];
        for ((channel, (&x, &w)), slot) in self.channels.iter_mut().zip(input.iter().zip(&wet)).zip(&mut out) {
            let w = w * correction;
            let mixed = if self.dry_running {
                let dry = channel.dry(x, f.kernel);
                (w - dry).mul_add(mix, dry)
            } else {
                w
            };
            *slot = mixed * output;
        }
        out
    }
}
