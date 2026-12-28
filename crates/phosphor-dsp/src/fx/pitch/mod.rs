//! Pitch Shifter 1: a track, a bus or the whole mix moved up or down, in
//! the analogue way — exact pitch from a resampler, as a tape played faster
//! or slower, with its length put back.
//!
//! # Plumbing first
//!
//! This stage is the shape every mode fills: the input kept at twice the
//! session's rate, a dry path delayed by exactly the mode's latency, the
//! mix, and a bypass the effect takes itself so that switching it never
//! moves the track in time.

mod latency;
mod params;
mod ring;
mod sounds;
#[cfg(test)]
mod tests;

pub use latency::{latency, mode_latency};
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::oversample::Decimator;
use ring::Ring;

/// How long the bypass takes to cross over: the mixer's own bypass fade, so
/// a pitch shifter switches as every other slot does.
pub const BYPASS_SECONDS: f64 = 0.008;

/// The pitch shifter.
pub struct PitchShifter {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    /// The input at the inner rate, which every mode reads.
    input: Ring,
    /// The dry path's way out of the inner rate.
    dry_down: [Decimator; 2],
    /// Inner samples behind the write head the current mode reads.
    behind: u64,
    /// How much of the effect is in the signal: 1 in, 0 bypassed. Linear,
    /// so the switch lands.
    engaged: Smoother,
    engage_step: f64,
    mix: Smoother,
    host_a: f64,
}

impl PitchShifter {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let mut shifter = Self {
            sample_rate: 0.0,
            params: default_natural_params(),
            input: Ring::new(64),
            dry_down: [Decimator::new(); 2],
            behind: 0,
            engaged: Smoother { value: 1.0, target: 1.0 },
            engage_step: 1.0,
            mix: Smoother::default(),
            host_a: 1.0,
        };
        shifter.set_sample_rate(sample_rate);
        shifter
    }

    /// Rebuild for a new rate. Allocates: called from the effect's `init`,
    /// never while audio runs.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        if (fs - self.sample_rate).abs() < 1.0 {
            return;
        }
        self.sample_rate = fs;
        let deepest = Mode::ALL.iter().map(|&m| latency::inner_latency(m, fs)).max().unwrap_or(0);
        self.input = Ring::new(deepest + 4096);
        self.engage_step = 1.0 / (BYPASS_SECONDS * fs);
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.snap();
        self.reset();
    }

    /// Drop every tail and every history.
    pub fn reset(&mut self) {
        self.input.clear();
        self.dry_down = [Decimator::new(); 2];
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the shifter that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve();
        self.mix.snap(self.mix.target);
        self.engaged.snap(self.engaged.target);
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

    /// Session samples of delay at the current settings.
    #[must_use]
    pub fn latency(&self) -> usize {
        latency(&self.params, self.sample_rate)
    }

    /// Take the effect out of the signal (`true`) or put it back, over the
    /// bypass fade. Bypassed, what comes out is the dry input delayed by
    /// the same latency, so the track never moves in time and nothing
    /// re-plans; the engines rest, and their tails are dropped once the
    /// fade lands.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// The controls' targets, settled once a block.
    fn resolve(&mut self) {
        self.mix.target = f64::from(self.params[PARAM_MIX]) / 100.0;
        self.behind = latency::inner_latency(mode_of(&self.params), self.sample_rate) as u64;
    }

    /// Rewrite one block in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.resolve();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.process_sample(*l, *r);
        }
    }

    #[inline]
    fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.input.push(f64::from(left), f64::from(right));
        // Plumbing only: no engine yet, so in or out, wet or dry, what
        // comes out is the input at the mode's latency.
        let dry = self.dry();
        self.engaged.advance_linear(self.engage_step);
        self.mix.advance(self.host_a);
        (dry[0] as f32, dry[1] as f32)
    }

    /// The input delayed by the mode's latency, through the same filters
    /// the wet passes, so at no shift the two are the same signal.
    #[inline]
    fn dry(&mut self) -> [f64; 2] {
        let first = self.input.written() as i64 - self.behind as i64 - 2;
        let mut out = [0.0; 2];
        for (channel, out) in out.iter_mut().enumerate() {
            *out = self.dry_down[channel].downsample(self.input.at(channel, first), self.input.at(channel, first + 1));
        }
        out
    }
}
