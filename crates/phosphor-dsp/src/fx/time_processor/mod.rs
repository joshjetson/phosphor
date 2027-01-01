//! Time Processor 1: a stereo analogue time processor — two bucket-brigade
//! delay lines of 0.5 to 50 ms, a modulator, a compander and feedback —
//! inspired by a classic 1970s studio unit.
//!
//! # What it is
//!
//! The unit it follows was a hi-fi bucket brigade: flat to 15 kHz at short
//! delays, about 90 dB from its clip to its hiss, and sold for flanging,
//! chorus, doubling, vibrato and Doppler in a studio rather than as a murky
//! pedal. So the sound here is clean first, and its character is the
//! physics of a sampled line under a moving clock: a sweep is a glide, a
//! long delay darkens and folds the top back as the clock slows, the
//! compander breathes on the repeats, and two identical lines in antiphase
//! cancel to nothing — the through-zero flange the unit was known for.
//!
//! ```text
//! in ─┬────────────────────────────────────────── dry, untouched ──┐
//!     └─ ↑2 ─ the pair: two lines, routing, phase, pan, expand ─ ↓2 ┴─ mix
//!             (see `stereo`; each line is `line`)                ·output
//! ```
//!
//! The lines run at twice the session's rate below 88.2 kHz, where the
//! bucket brigade's own resampling would otherwise add aliasing of its own,
//! and at the session's rate above it.
//!
//! # What it keeps from the rest of the house
//!
//! Zero reported latency, and a dry path no filter touches, so a mix of
//! zero is the input bit for bit. Every control glides per sample. The
//! noise is a seeded stream and every flush is on a count of samples, so a
//! render cut into any blocks is the same render to the bit.

mod compander;
mod filters;
mod line;
mod modulation;
mod params;
mod sounds;
mod stereo;
#[cfg(test)]
mod tests;

pub use modulation::{sweep_ms, swept_ms};
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use phosphor_plugin::TransportInfo;

use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::level::db_to_gain;
use crate::oversample::Oversampler;
use line::Voicing;
use modulation::Sweep;
use stereo::{Controls, Pair};

/// Stages in each line: twice the mono unit's 1024, for 50 ms at the
/// slowest clock it ran. The stereo unit's own count is an estimate.
const STAGES: usize = 2048;

/// Below this session rate the lines run at twice it.
const OVERSAMPLE_BELOW: f64 = 88_200.0;

/// How many samples pass between flushes of the memories.
const FLUSH_EVERY: u32 = 1024;

/// The stereo time processor.
pub struct TimeProcessor {
    sample_rate: f64,
    /// The rate the lines run at: twice the session's, or the session's.
    rate: f64,
    params: [f32; PARAM_COUNT],
    pair: Pair,
    sweep: Sweep,
    voicing: Voicing,
    oversampler: [Oversampler; 2],
    /// The glides' one-pole coefficients at the lines' rate and at the
    /// session's: the mix and the output move once a session sample.
    smooth_a: f64,
    host_a: f64,
    until_flush: u32,

    delay: [Smoother; 2],
    input: Smoother,
    feedback: Smoother,
    balance: Smoother,
    spread: Smoother,
    mix: Smoother,
    output: Smoother,
}

impl TimeProcessor {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let rate = internal_rate(sample_rate);
        let mut processor = Self {
            sample_rate: 0.0,
            rate,
            params: default_natural_params(),
            pair: Pair::new(STAGES, rate),
            sweep: Sweep::new(),
            voicing: Voicing::new(rate),
            oversampler: [Oversampler::new(), Oversampler::new()],
            smooth_a: 1.0,
            host_a: 1.0,
            until_flush: FLUSH_EVERY,
            delay: [Smoother::default(); 2],
            input: Smoother::default(),
            feedback: Smoother::default(),
            balance: Smoother::default(),
            spread: Smoother::default(),
            mix: Smoother::default(),
            output: Smoother::default(),
        };
        processor.build(sample_rate);
        processor
    }

    /// Redesign for a new rate. Allocates nothing: the lines' rings are
    /// sized for the fastest rate there is.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        if sample_rate.is_finite() && sample_rate > 0.0 && (sample_rate - self.sample_rate).abs() >= 1.0 {
            self.build(sample_rate);
        }
    }

    fn build(&mut self, sample_rate: f64) {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        self.sample_rate = fs;
        self.rate = internal_rate(fs);
        self.voicing = Voicing::new(self.rate);
        self.pair.set_rate(self.rate);
        self.sweep.set_rate(self.rate);
        self.smooth_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * self.rate)).exp();
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.snap();
        self.reset();
    }

    /// Drop every tail: the lines empty and resting, the oversamplers
    /// clear.
    pub fn reset(&mut self) {
        self.pair.reset(self.samples(self.delay.map(|d| d.value)));
        self.sweep.reset();
        self.oversampler.iter_mut().for_each(Oversampler::clear);
        self.until_flush = FLUSH_EVERY;
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the processor that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve(&TransportInfo::default(), 0);
        let gains = [&mut self.input, &mut self.feedback, &mut self.balance, &mut self.spread, &mut self.mix, &mut self.output];
        for s in self.delay.iter_mut().chain(gains) {
            s.snap(s.target);
        }
        self.pair.snap();
        self.sweep.snap(self.delay.map(|d| d.value));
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

    /// Where the sweep is in its cycle, 0 to 1: the panel's live dot.
    #[must_use]
    pub fn sweep_phase(&self) -> f64 {
        self.sweep.phase()
    }

    /// The loudest the input has driven the stages since the last ask, in
    /// dB against their clip — the hardware's headroom lights — and start
    /// counting again. Read once a block.
    pub fn take_headroom_db(&mut self) -> f32 {
        (20.0 * self.pair.take_drive().max(1.0e-9).log10()) as f32
    }

    /// Milliseconds to samples at the lines' rate.
    fn samples(&self, ms: [f64; 2]) -> [f64; 2] {
        ms.map(|ms| ms * self.rate / 1000.0)
    }

    /// The controls' targets and the sweep's place, settled once a block of
    /// `frames` at the song's position `transport`.
    fn resolve(&mut self, transport: &TransportInfo, frames: usize) {
        self.sweep.resolve(&self.params, transport, self.rate, self.sample_rate, frames);
        let p = self.params.map(f64::from);
        self.delay[0].target = p[PARAM_DELAY_A];
        self.delay[1].target = p[PARAM_DELAY_B];
        self.input.target = db_to_gain(p[PARAM_INPUT_DB]);
        self.feedback.target = p[PARAM_FEEDBACK] / 100.0;
        self.balance.target = p[PARAM_BALANCE] / 100.0;
        self.spread.target = p[PARAM_SPREAD] / 100.0;
        self.mix.target = p[PARAM_MIX] / 100.0;
        self.output.target = db_to_gain(p[PARAM_OUTPUT_DB]);
        for (phase, index) in self.pair.phase.iter_mut().zip([PARAM_PHASE_A, PARAM_PHASE_B]) {
            phase.target = if is_on(&self.params, index) { -1.0 } else { 1.0 };
        }
        self.pair.set_route(route_of(&self.params));
    }

    /// Rewrite one block in place, at the song's position at its start.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &TransportInfo) {
        self.resolve(transport, left.len().min(right.len()));
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.process_sample(*l, *r);
        }
    }

    /// One frame. At a mix of zero the lines still run — so bringing the mix
    /// up joins a sound already in motion — and what comes out is the input,
    /// untouched.
    #[inline]
    fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        let (l, r) = (f64::from(left), f64::from(right));
        let (wet_l, wet_r) = if self.rate > self.sample_rate {
            let (l0, l1) = self.oversampler[0].upsample(l);
            let (r0, r1) = self.oversampler[1].upsample(r);
            let (a_l, a_r) = self.internal(l0, r0);
            let (b_l, b_r) = self.internal(l1, r1);
            (self.oversampler[0].downsample(a_l, b_l), self.oversampler[1].downsample(a_r, b_r))
        } else {
            self.internal(l, r)
        };
        let mix = self.mix.advance(self.host_a);
        let output = self.output.advance(self.host_a);
        if mix == 0.0 {
            return (left, right);
        }
        let dry = 1.0 - mix;
        ((wet_l * output).mul_add(mix, l * dry) as f32, (wet_r * output).mul_add(mix, r * dry) as f32)
    }

    /// One sample at the lines' rate.
    #[inline]
    fn internal(&mut self, left: f64, right: f64) -> (f64, f64) {
        let controls = self.controls();
        self.pair.tick(left, right, &controls, &self.voicing)
    }

    /// One sample at the lines' rate of everything that moves whether or not
    /// anything comes in: the flush count, the glides and the sweep.
    #[inline]
    fn controls(&mut self) -> Controls {
        // Flushed on a count of samples rather than at the end of a block,
        // so a render cut into different blocks is the same render, bit for
        // bit, even on a tail fading into nothing.
        self.until_flush -= 1;
        if self.until_flush == 0 {
            self.until_flush = FLUSH_EVERY;
            self.pair.flush();
        }
        let a = self.smooth_a;
        let centre = [self.delay[0].advance(a), self.delay[1].advance(a)];
        let swept = self.sweep.tick(centre, a);
        Controls {
            input: self.input.advance(a),
            feedback: self.feedback.advance(a),
            balance: self.balance.advance(a),
            spread: self.spread.advance(a),
            delay: self.samples(swept),
        }
    }

    /// Whether a block of silence would put out nothing but zeros and
    /// leave the processor as it found it, but for what
    /// [`TimeProcessor::rest`] moves on: the lines resting — they rest
    /// themselves once their tail is gone, and make no hiss while they do —
    /// and the oversamplers' histories empty of the last of it.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        self.pair.is_resting() && (self.rate == self.sample_rate || self.oversampler.iter().all(Oversampler::is_silent))
    }

    /// Stand in for a block of `frames` of silence at the song's position
    /// `transport` while [`TimeProcessor::at_rest`] says so: the block's
    /// controls settled, then the glides and the sweep moved on sample for
    /// sample exactly as `process` moves them, the lines left resting.
    pub fn rest(&mut self, frames: usize, transport: &TransportInfo) {
        self.resolve(transport, frames);
        let ticks = if self.rate > self.sample_rate { 2 } else { 1 };
        for _ in 0..frames * ticks {
            self.controls();
        }
        self.mix.settle(self.host_a, frames);
        self.output.settle(self.host_a, frames);
    }
}

/// The rate the lines run at for a session rate.
fn internal_rate(sample_rate: f64) -> f64 {
    if sample_rate < OVERSAMPLE_BELOW { 2.0 * sample_rate } else { sample_rate }
}
