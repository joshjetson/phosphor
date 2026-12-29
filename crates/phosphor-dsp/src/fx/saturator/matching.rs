//! The automatic gain's second half: the music's own loudness, matched.
//!
//! The first half is exact and instant — the curve's level on a sine at
//! −12 dBFS, at the drive set (`curve_gain`) — so a turn of the drive never
//! jumps the level. But a curve driven hard squares everything off to its
//! rail, and how loud a squared-off signal is depends on what went in: a
//! chord of saws, whose peaks stand well above its body, came out 4.6 dB
//! louder than it went in at 18 dB of drive, matched on a sine alone. So
//! the wet, already matched on the sine, is held to the input's loudness
//! by the slow ratio of their two mean squares — a third of a second each,
//! both channels together so the image stays put — within ±12 dB, and
//! held still whenever the input is silent, so a gap between notes never
//! winds it up.

use super::params::{mode_of, natural_param, PARAM_BIAS, PARAM_DRIVE};
use super::shapes::Mode;
use crate::level::db_to_gain;

/// The shaper's offset at the top of the bias travel.
const BIAS_MAX: f64 = 0.6;
/// The level the first half is matched at: a sine peaking at −12 dBFS.
pub(super) const MATCH_PEAK: f64 = 0.251_188_643_150_958;
/// Points a cycle the matching sine is sampled at: past the curves'
/// harmonics that matter, and a moment's work.
const MATCH_POINTS: usize = 64;

/// The level a sine at [`MATCH_PEAK`] comes out of `mode` at, driven by
/// `drive` and offset by `bias`, against its level going in — what the
/// automatic gain's first half divides by.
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
pub(super) fn shaping(params: &[f32]) -> (Mode, f64, f64) {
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

/// How long each mean square remembers, in seconds.
const MEMORY_SECONDS: f64 = 0.3;
/// How slowly the correction itself follows the two, in seconds. The
/// ratio of two mean squares still swings within a beat — a kick's front
/// is squashed more than its tail — and followed straight it pumped a
/// driven drum loop 3.4 dB; this far behind, the swing is gone and what
/// is left is the music's own level difference. Until it has heard that
/// long it takes the plain mean of all it has heard, so the first bar is
/// as well matched as the music so far allows rather than a slow climb.
const SETTLE_SECONDS: f64 = 1.5;
/// The most the correction moves either way, as a gain: ±12 dB.
const MOST: f64 = 3.981_071_705_534_973;
/// A mean square under this (−80 dBFS) is silence, and moves nothing.
const QUIET: f64 = 1.0e-8;

/// The two mean squares and the correction they make.
#[derive(Debug, Clone, Copy)]
pub(super) struct Matching {
    input: f64,
    output: f64,
    a: f64,
    settle: f64,
    /// The correction the two mean squares ask for, and the one applied.
    wanted: f64,
    pub(super) gain: f64,
    /// Frames of music heard since the last clear, until the settling
    /// takes over.
    heard: f64,
}

impl Matching {
    pub(super) fn new() -> Self {
        Self { input: 0.0, output: 0.0, a: 1.0, settle: 1.0, wanted: 1.0, gain: 1.0, heard: 0.0 }
    }

    pub(super) fn set_rate(&mut self, sample_rate: f64) {
        self.a = 1.0 - (-1.0 / (MEMORY_SECONDS * sample_rate)).exp();
        self.settle = 1.0 - (-1.0 / (SETTLE_SECONDS * sample_rate)).exp();
    }

    /// Back to no correction.
    pub(super) fn clear(&mut self) {
        self.input = 0.0;
        self.output = 0.0;
        self.wanted = 1.0;
        self.gain = 1.0;
        self.heard = 0.0;
    }

    /// One frame: the dry's and the wet's power (both channels summed),
    /// and the correction for the wet now.
    #[inline]
    pub(super) fn tick(&mut self, dry_power: f64, wet_power: f64) -> f64 {
        self.input += self.a * (dry_power - self.input);
        self.output += self.a * (wet_power - self.output);
        if self.input > QUIET && self.output > QUIET {
            self.wanted = (self.input / self.output).sqrt().clamp(1.0 / MOST, MOST);
            if self.heard * self.settle < 1.0 {
                self.heard += 1.0;
            }
        }
        let k = if self.heard * self.settle < 1.0 { 1.0 / self.heard.max(1.0) } else { self.settle };
        self.gain += k * (self.wanted - self.gain);
        self.gain
    }
}
