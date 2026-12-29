//! What moves the cutoff: an LFO seated on the song and an envelope
//! follower, each in octaves.
//!
//! The LFO is the house's: its phase follows the song as the time
//! processor's sweep does ([`SongPhase`]), so a synced wobble lands on the
//! beat in playback and in an export alike, and its shapes are the ones
//! every instrument LFO runs (`synth::Wave`), sample and hold on its fixed
//! walk so a render repeats. The right channel can run up to half a cycle
//! behind the left — the stereo phase every auto-filter has — and each
//! channel's level slews over a millisecond, so a square or a step of the
//! sample and hold moves the corner fast but never as a click.
//!
//! The follower is the compressor's decoupled peak detector (Giannoulis,
//! Massberg and Reiss), on the louder of the two channels of whatever it
//! hears — the track, or the slot's key — and it reads in decibels over a
//! 48 dB window, so a quiet passage still moves the filter in proportion to
//! how loud it sounds rather than not at all.

use phosphor_plugin::TransportInfo;

use super::params::*;
use crate::fx::compressor::{compensated_release, one_pole, PeakDetector};
use crate::fx::song_phase::{Rate, SongPhase};
use crate::synth::Wave;
use crate::wavetable::lfo::DIVISIONS;

/// How long a step of the LFO takes to arrive.
const SLEW_SECONDS: f64 = 0.001;

/// The follower's window: a level this far under full scale is the bottom
/// of the envelope, full scale its top.
const WINDOW_DB: f64 = 48.0;

/// The LFO, both channels.
pub(super) struct Lfo {
    clock: SongPhase,
    slewed: [f64; 2],
    slew_a: f64,
}

impl Lfo {
    pub(super) fn new() -> Self {
        Self { clock: SongPhase::new(), slewed: [0.0; 2], slew_a: 1.0 }
    }

    pub(super) fn set_rate(&mut self, sample_rate: f64) {
        self.slew_a = 1.0 - (-1.0 / (SLEW_SECONDS * sample_rate)).exp();
    }

    pub(super) fn reset(&mut self) {
        self.clock.reset();
        self.slewed = [0.0; 2];
    }

    /// Where in its cycle the LFO is, 0 to 1: the panel's live dot.
    pub(super) fn phase(&self) -> f64 {
        self.clock.phase()
    }

    /// The rate for this block and where the song puts the phase.
    pub(super) fn resolve(&mut self, params: &[f32], transport: &TransportInfo, sample_rate: f64, frames: usize) {
        let rate = if is_synced(params) {
            Rate::Beats(DIVISIONS[division_of(params)].1)
        } else {
            Rate::Hz(f64::from(params[PARAM_RATE]))
        };
        self.clock.resolve(rate, transport, sample_rate, sample_rate, frames);
    }

    /// One sample: each channel's level, −1 to 1, the right `offset` of a
    /// cycle behind the left.
    #[inline]
    pub(super) fn tick(&mut self, wave: Wave, offset: f64) -> [f64; 2] {
        let phase = self.clock.tick();
        let cycle = self.clock.cycle();
        let (right, right_cycle) = if phase + offset >= 1.0 { (phase + offset - 1.0, cycle + 1) } else { (phase + offset, cycle) };
        let targets = [wave.at(phase, cycle), wave.at(right, right_cycle)];
        for (slewed, target) in self.slewed.iter_mut().zip(targets) {
            *slewed = self.slew_a.mul_add(target - *slewed, *slewed);
        }
        self.slewed
    }
}

/// The envelope follower.
pub(super) struct Follower {
    detector: PeakDetector,
    attack_a: f64,
    release_a: f64,
    /// The times the coefficients were worked for, so a block only works
    /// them again when a knob has moved.
    times: (f32, f32),
}

impl Follower {
    pub(super) fn new() -> Self {
        Self { detector: PeakDetector::new(), attack_a: 0.0, release_a: 0.0, times: (f32::NAN, f32::NAN) }
    }

    pub(super) fn reset(&mut self) {
        self.detector.clear();
    }

    /// Work the ballistics for `params` at `sample_rate`, when they moved.
    pub(super) fn resolve(&mut self, params: &[f32], sample_rate: f64) {
        let times = (params[PARAM_ATTACK], params[PARAM_RELEASE]);
        if times == self.times {
            return;
        }
        self.times = times;
        let (attack, release) = (f64::from(times.0) / 1000.0, f64::from(times.1) / 1000.0);
        self.attack_a = one_pole(attack, sample_rate);
        self.release_a = compensated_release(attack, release, sample_rate);
    }

    /// Forget the rate the coefficients were worked at.
    pub(super) fn invalidate(&mut self) {
        self.times = (f32::NAN, f32::NAN);
    }

    /// One sample of the level heard, `peak` the louder channel's size:
    /// the envelope, 0 to 1 — worked out only when `wanted`, though the
    /// detector always runs, so an amount turned up meets a follower that
    /// has been listening all along.
    #[inline]
    pub(super) fn tick(&mut self, peak: f64, wanted: bool) -> f64 {
        let held = self.detector.tick(peak, self.attack_a, self.release_a);
        if !wanted || held <= 0.0 {
            return 0.0;
        }
        (1.0 + 20.0 * held.log10() / WINDOW_DB).clamp(0.0, 1.0)
    }
}
