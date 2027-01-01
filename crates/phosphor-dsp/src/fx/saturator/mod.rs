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
//! The halfbands and the crush's kernel hold the sound back [`LATENCY`]
//! samples, which it declares, so the mix keeps everything else in time
//! with it; it takes its own bypass, so a bypassed saturator keeps that
//! delay and nothing re-plans.

mod channel;
mod crush;
mod matching;
mod params;
mod shapes;
mod sounds;
#[cfg(test)]
mod tests;

pub use matching::{curve_gain, matched_db, transfer};
pub use params::*;
pub use shapes::Mode;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use std::sync::LazyLock;

use crate::clock_kernel::{Kernel, KERNEL};
use crate::dc_block::{DcBlock, OUTPUT_HZ};
use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::held_bypass::HeldBypass;
use crate::level::{db_to_gain, finite_or_silent};
use crate::memo::Memo;
use channel::{Channel, Frame};
use crush::CLOCK_FADE_SECONDS;
use matching::{shaping, Matching};

/// How long a change of mode takes to cross over.
const CROSS_SECONDS: f64 = 0.020;
/// How many times the session's rate the curve and the crush run at.
const OVERSAMPLE: f64 = 4.0;
/// Where the tone tilts about.
const TILT_HZ: f64 = 1_000.0;

/// Samples the saturator holds its sound back, at every rate and every
/// setting: the house halfband's pair from the session's rate to twice it,
/// the short linear pair from twice to four times, the crush's kernels
/// (at four times the rate, in the path with the crush off too, so the
/// delay never changes) and the curve's half-sample average. A
/// cross-correlation puts them at 10.97 samples at 44.1, 48 and 96 kHz
/// (`tests::latency`). Declared, so the mix
/// holds every other path back by it and a dry copy beside a saturated one
/// lines up rather than combing; the clocked crush's hold adds half its own
/// period on top, which is the sound of a sample-and-hold, not a delay.
pub const LATENCY: usize = 11;

/// One frame's glides, before the curve is worked from them.
struct Moves {
    drive: f64,
    bias: f64,
    low: f64,
    high: f64,
    bits: f64,
    rate: f64,
    clock: f64,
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
    /// The input held back by [`LATENCY`]: what a bypassed saturator plays.
    bypass: HeldBypass,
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
            bypass: HeldBypass::new(LATENCY),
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
        self.bypass.set_rate(fs);
        self.snap();
        self.reset();
    }

    /// Drop every tail, and the music's matching with it.
    pub fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::clear);
        self.matching.clear();
        self.bypass.clear();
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
        self.bypass.snap();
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
        self.follow_mix();
        // A bad sample is silence at the door; anything that still goes
        // wrong inside is found at the block's end and the saturator starts
        // again from silence, rather than every sample after it being lost.
        let mut sound = true;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let input = [finite_or_silent(*l), finite_or_silent(*r)];
            let frame = self.tick(input);
            sound &= frame[0].is_finite() && frame[1].is_finite();
            *l = frame[0] as f32;
            *r = frame[1] as f32;
        }
        if !sound {
            self.reset();
        }
    }

    /// Start or stop the dry side for this block's mix: it runs while a mix
    /// under 100 % asks for it, and is cleared when it stops.
    fn follow_mix(&mut self) {
        let dry_wanted = self.mix.target < 1.0 || self.mix.value < 1.0;
        if self.dry_running && !dry_wanted {
            self.channels.iter_mut().for_each(Channel::clear_dry);
        }
        self.dry_running = dry_wanted;
    }

    /// Whether a block of silence would put out zeros and change nothing
    /// but what [`Self::rest`] moves: every channel empty with its curve
    /// sitting still at the bias the controls ask for — a bias on the move
    /// would push its offset through to the blocker — and the bypass's
    /// held input silent. The music's matching and the glides may still
    /// be moving.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        let (.., target) = shaping(&self.params);
        let bias = Smoother { value: self.bias.value, target };
        bias.is_still(self.host_a) && self.bypass.is_silent() && self.channels.iter().all(|c| c.is_silent(bias.value))
    }

    /// Stand in for [`Self::process`] over `frames` frames of silence while
    /// [`Self::at_rest`] says so: the block's targets read, and frame by
    /// frame every glide, the crossover, the crush's clocks and the
    /// matching moved exactly as the frames would have moved them.
    pub fn rest(&mut self, frames: usize) {
        self.resolve();
        self.follow_mix();
        for _ in 0..frames {
            let m = self.moves();
            self.gains();
            self.matching.tick(0.0, 0.0);
            let step = self.crush_step(m.rate);
            for channel in &mut self.channels {
                channel.idle(step, m.clock);
            }
        }
        self.bypass.idle(frames);
    }

    /// Bypassed, the saturator passes its input held back by [`LATENCY`],
    /// crossing over in the mixer's own fade, so the mix never moves.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.bypass.set_bypassed(bypassed);
    }

    /// Every glide the curve and the crush run on moved on a sample, and
    /// the crossover with them: what a frame of sound and a frame of rest
    /// both move.
    #[inline]
    fn moves(&mut self) -> Moves {
        let a = self.host_a;
        let (drive, bias) = (self.drive.advance(a), self.bias.advance(a));
        let (low, high) = (self.tilt_low.advance(a), self.tilt_high.advance(a));
        let bits = self.bits.advance(a);
        let rate = self.rate.advance(a);
        self.across = (self.across + self.cross_step).min(1.0);
        let clock = self.clock.advance_linear(self.clock_step);
        Moves { drive, bias, low, high, bits, rate, clock }
    }

    /// The crush clock's advance a sample at the rate it runs at, for a
    /// clock of `rate` hertz.
    #[inline]
    fn crush_step(&self, rate: f64) -> f64 {
        (rate / (OVERSAMPLE * self.sample_rate)).min(1.0)
    }

    /// The gains after the curve moved on a sample: the makeup, how much
    /// of the matching is on, the mix and the output.
    #[inline]
    fn gains(&mut self) -> (f64, f64, f64, f64) {
        let a = self.host_a;
        let makeup = self.makeup.advance(a);
        let auto = self.auto.advance(a);
        let mix = self.mix.advance_linear(self.linear_step);
        let output = self.output.advance(a);
        (makeup, auto, mix, output)
    }

    /// The numbers this frame runs on, every glide moved on a sample.
    #[inline]
    fn frame(&mut self) -> Frame {
        let Moves { drive, bias, low, high, bits, rate, clock } = self.moves();
        let (mode, previous, across) = (self.mode, self.previous, self.across);
        let rest = if across < 1.0 { (mode.curve(bias) - previous.curve(bias)).mul_add(across, previous.curve(bias)) } else { mode.curve(bias) };
        Frame {
            drive,
            bias,
            mode,
            previous,
            across,
            rest,
            step: self.crush_step(rate),
            // A word this long is no word: the crush is out of the way, and
            // comes in smoothly as the bits come down.
            steps: (bits < f64::from(BITS_OFF) - 1.0e-3).then(|| (bits - 1.0).exp2()),
            clock,
            kernel: self.kernel,
            dc_pole: self.dc_pole,
            tilt_gain: self.tilt_gain,
            low,
            high,
        }
    }

    /// One frame of both channels.
    #[inline]
    fn tick(&mut self, frame: [f32; 2]) -> [f64; 2] {
        let input = frame.map(f64::from);
        let f = self.frame();
        self.heat = self.heat.max(f.drive * input[0].abs().max(input[1].abs()));
        let (makeup, auto, mix, output) = self.gains();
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
        self.bypass.tick(frame, out)
    }
}
