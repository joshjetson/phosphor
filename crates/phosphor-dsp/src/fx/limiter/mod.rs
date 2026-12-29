//! The limiter: a look-ahead true-peak brickwall that cannot go over its
//! ceiling, for a track, a return or the whole song.
//!
//! ```text
//! in ─ ×gain ─ clip stage ─┬─────────────── held back ───────────────┬─ ×g ─ belt ─ out
//!                          └─ detector ─ required gain ─ window min ─ │
//!                              (true peak)  (ceiling/peak)  (+hold)   │
//!                                                release ─ two boxes ─┘
//! ```
//!
//! The house already had two half-limiters: the master's safety limiter
//! (sample peak, instant, no look-ahead — right as a last guard, three
//! decibels over in true peak on bright material) and the compressor (no
//! latency, so the front of every step passes). This one looks ahead, reads
//! between the samples, and promises the line: the house meter reading its
//! output never reads over the ceiling, and an ideal reconstruction reads at
//! most a few hundredths of a decibel over. It is built from Signalsmith's
//! construction — a moving minimum of the gain each sample needs, then two
//! moving averages that fit inside it — with a release-side hold that keeps
//! a limited bass from being ridden cycle by cycle (`reduction`, `release`,
//! `smooth`), and a detector that is the whole of the accuracy (`detect`).
//!
//! # What it keeps from the rest of the house
//!
//! The delay is constant — the slowest style's look-ahead, the detector and
//! the clip stage, about 6 ms — declared, and compensated by the mix, so no
//! control ever moves the sound in time. The gain is smoothed *before* the
//! detector, so the promise covers any automation of it. Every state is per
//! sample and counted from the effect's own start, so a render cut into any
//! blocks is the same render to the bit. Nothing allocates in `process`.

mod clip;
mod detect;
mod lane;
mod listen;
mod params;
mod reduction;
mod release;
mod smooth;
mod styles;
mod window;
#[cfg(test)]
mod tests;

pub use listen::{Listen, LISTEN_DELTA, LISTEN_MATCHED, LISTEN_OFF, LISTEN_WATCHED};
pub use params::*;
pub use styles::{matches_style, recall, style_of, Recovery, Style, STYLES};

use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::meter::level_of;
use clip::Clip;
use detect::Detector;
use crate::frame_delay::FrameDelay;
use listen::Listener;
use reduction::Reduction;

/// How long the bypass takes to cross over: the mixer's own bypass fade, so
/// a limiter switches as every other slot does.
pub const BYPASS_SECONDS: f64 = 0.008;

/// The master's safety limiter's line, linear: −1.0024 dBFS. A limiter
/// whose ceiling is at or under −1.0 dB holds to the lower of the two, so on
/// the master the safety limiter behind it never has anything to do. The
/// engine's own constant; a test where the two crates meet holds them equal.
pub const SAFETY_LINE: f32 = 0.891;

/// The limiter.
pub struct Limiter {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    /// The drive and the line, linear, gliding at the house's time.
    gain: Smoother,
    ceiling: Smoother,
    glide_a: f64,
    /// The clip stage, or its plain delay while it is off.
    clip: Clip,
    detector: Detector,
    reduction: Reduction,
    /// The signal waiting for its gain.
    held: FrameDelay,
    /// The input, held back by the whole latency: what a bypassed limiter
    /// passes, so switching it off never moves the track in time.
    dry: FrameDelay,
    /// What the speakers are given while the player listens in.
    listener: Listener,
    /// 1 in the signal, 0 bypassed; linear, so the switch lands.
    engaged: Smoother,
    engage_step: f64,
    /// The lowest gain applied in the last block, for the meter.
    block_min: f32,
}

impl Limiter {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let fs = valid_rate(sample_rate);
        let params = default_natural_params();
        let reduction = Reduction::new(fs, style_of(&params));
        let glide_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        let mut limiter = Self {
            sample_rate: fs,
            params,
            gain: Smoother::default(),
            ceiling: Smoother::default(),
            glide_a,
            clip: Clip::new(fs, glide_a),
            detector: Detector::new(),
            held: FrameDelay::new(reduction.delay()),
            dry: FrameDelay::new(latency(fs)),
            listener: Listener::new(latency(fs), fs),
            reduction,
            engaged: Smoother { value: 1.0, target: 1.0 },
            engage_step: 1.0 / (BYPASS_SECONDS * fs),
            block_min: 1.0,
        };
        limiter.snap();
        limiter.reset();
        limiter
    }

    /// Rebuild for a new rate, keeping the controls. Allocates: called from
    /// the effect's `init`, never while audio runs.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = valid_rate(sample_rate);
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        let params = self.params;
        let bypassed = self.engaged.target == 0.0;
        *self = Self::new(fs);
        self.params = params;
        self.set_bypassed(bypassed);
        self.snap();
        self.reset();
    }

    /// Drop every tail: the held signal, the detector's history, every
    /// reduction.
    pub fn reset(&mut self) {
        self.clip.clear();
        self.detector.clear();
        self.held.clear();
        self.dry.clear();
        self.listener.clear();
        self.reduction.clear(self.ceiling.value as f32);
        self.block_min = 1.0;
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the limiter that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve(true);
        for s in [&mut self.gain, &mut self.ceiling, &mut self.engaged] {
            s.snap(s.target);
        }
        self.clip.snap();
    }

    /// What the speakers are given, from the panel's monitor (see
    /// [`Listen`] and the `LISTEN_` settings): never part of a render,
    /// never saved. Real-time safe.
    pub fn set_monitor(&mut self, monitor: u8) {
        self.listener.set(monitor);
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

    /// Session samples of delay: the same at every setting.
    #[must_use]
    pub fn latency(&self) -> usize {
        latency(self.sample_rate)
    }

    /// The lowest gain the last block applied, linear: what the meter draws.
    #[must_use]
    pub fn block_min_gain(&self) -> f32 {
        self.block_min
    }

    /// Take the limiter out of the signal (`true`) or put it back, over the
    /// bypass fade. Bypassed, what comes out is the input delayed by the
    /// same latency, so the track never moves in time and nothing
    /// re-plans. The limiter keeps running underneath, so putting it back
    /// is instant and already right about the music it has heard.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.target = if bypassed { 0.0 } else { 1.0 };
    }

    #[cfg(test)]
    pub(crate) fn hold_gate_off(&mut self) {
        self.detector.hold_gate_off();
    }

    /// The controls' targets, settled once a block; `at_once` takes a new
    /// style without crossing over.
    fn resolve(&mut self, at_once: bool) {
        let p = self.params;
        self.gain.target = f64::from(level_of(p[PARAM_GAIN]));
        self.ceiling.target = f64::from(line(p[PARAM_CEILING]));
        self.reduction.set(style_of(&p), p[PARAM_RELEASE], at_once);
        self.clip.set(p[PARAM_CLIP]);
    }

    /// Rewrite one block in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.resolve(false);
        self.block_min = 1.0;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.process_sample(*l, *r);
        }
    }

    #[inline]
    fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        // A NaN or an infinity is silence here, before it can reach the
        // detector and poison every window after it.
        let input = [finite(left), finite(right)];
        let dry = self.dry.next(input);
        let drive = self.gain.advance(self.glide_a) as f32;
        // Driven, a sample near the top of f32 can overflow to infinity,
        // and the clip stage's filters would make that a NaN: both are
        // silenced again on the way in.
        let driven = [finite(input[0] * drive), finite(input[1] * drive)];
        let ceiling = self.ceiling.advance(self.glide_a) as f32;
        let clipped = self.clip.next(driven, ceiling);
        let x = [finite(clipped[0]), finite(clipped[1])];
        // The detector is told the line a peak is aimed at, which is what
        // its gate and its finer look are measured against.
        let reach = self.detector.push(x[0], x[1], ceiling * reduction::AIM);
        let g = self.reduction.next(reach, ceiling);
        let line = self.reduction.line_now();
        let held = self.held.next(x);
        // The belt: the gain cannot leave a sample over its line, and this
        // clamp is here because it is the cost of being wrong that decides,
        // as in the safety limiter.
        // A NaN passes a clamp, so it is turned to silence first.
        let limited = [finite(held[0] * g).clamp(-line, line), finite(held[1] * g).clamp(-line, line)];
        let wet = self.listener.next(input, (driven, drive), limited);
        let engaged = self.engaged.advance_linear(self.engage_step);
        self.block_min = self.block_min.min(if engaged > 0.0 { g } else { 1.0 });
        if engaged >= 1.0 {
            (wet[0], wet[1])
        } else if engaged <= 0.0 {
            (dry[0], dry[1])
        } else {
            let e = engaged as f32;
            (e.mul_add(wet[0] - dry[0], dry[0]), e.mul_add(wet[1] - dry[1], dry[1]))
        }
    }
}

/// The linear line a ceiling in dBTP holds to: at or under −1.0 dB, no
/// higher than the master's safety line, so a limiter at the default leaves
/// the safety limiter behind it idle (−1.0 dB is 0.8913 and the safety line
/// 0.891, which reads the same to a tenth of a decibel).
#[must_use]
pub fn line(ceiling_db: f32) -> f32 {
    let level = level_of(ceiling_db);
    if ceiling_db <= CEILING_DEFAULT_DB { level.min(SAFETY_LINE) } else { level }
}

fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}
