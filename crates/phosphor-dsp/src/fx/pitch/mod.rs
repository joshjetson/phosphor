//! Pitch Shifter 1: a track, a bus or the whole mix moved up or down, in
//! the analogue way — exact pitch from a resampler, as a tape played faster
//! or slower, with its length put back.
//!
//! ```text
//! in ─┬─ ↑2 ring ─┬─ dry, read at the mode's latency (`dry`) ────────────────┐
//!     │           └─ glide(st) → r ─┬─ tape: searched splices at r ─ ↓2 ───────┤ mix → out
//!     │                             ├─ harmonizer: blind splices, delay, feedback┤
//!     └─────────────────────────────┴─ clean: spectral stretch, then read at r ──┘
//! ```
//!
//! This file is the coordinator: the controls, the glide, the change of
//! mode, the mix and the bypass. The engines are `splice` (with `search`),
//! `harmonizer` and `spectral`, gathered in `engines`; what every mode
//! reads is a `ring`; how late each mode is, `latency`.
//!
//! # What it keeps from the rest of the house
//!
//! Every control glides per sample: the pitch in semitones at the glide's
//! own time, the gains at the house's. A mode change crosses over in 20 ms.
//! The latency is constant within a mode and declared, and the dry is read
//! at exactly that latency through the same filters the wet passes. Every
//! schedule counts samples from the effect's own start, so a render cut
//! into any blocks is the same render to the bit.

mod dry;
mod engines;
mod harmonizer;
mod history;
mod latency;
mod level;
mod params;
mod ring;
mod search;
mod sounds;
mod spectral;
mod splice;
#[cfg(test)]
mod tests;

pub use latency::{change_wait, latency, mode_latency, most_latency, prime_frames};
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use crate::glide::{Smoother, SMOOTH_SECONDS};
use dry::Dry;
use engines::{Controls, Engines};
use ring::Ring;

/// How long the bypass takes to cross over: the mixer's own bypass fade, so
/// a pitch shifter switches as every other slot does.
pub const BYPASS_SECONDS: f64 = 0.008;

/// How long a change of mode takes to cross over: the mixer's own time for
/// crossing from one delay to another (`RETIME_SECONDS` in the engine's
/// delay compensation), so the tracks held back for this one move to its
/// new delay alongside it. A test where both crates meet holds them equal.
pub const MODE_SECONDS: f64 = 0.020;

/// A shift this close to its target has arrived: the glide lands on it
/// exactly, so a shift back to none is a ratio of exactly one.
const ARRIVED: f64 = 1.0e-9;

/// The pitch shifter.
pub struct PitchShifter {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    /// The input at the inner rate, which every mode reads.
    input: Ring,
    engines: Engines,
    dry: Dry,
    /// The mode sounding, and the one it is crossing over from.
    mode: Mode,
    leaving: Option<Mode>,
    /// The mode the controls ask for, read once a block.
    wanted: Mode,
    crossing: Smoother,
    cross_step: f64,
    /// The pitch now, in semitones, gliding towards the controls'.
    shift: f64,
    shift_target: f64,
    glide_a: f64,
    rate: f64,
    /// How much of the effect is in the signal: 1 in, 0 bypassed. Linear,
    /// so the switch lands.
    engaged: Smoother,
    engage_step: f64,
    /// Bypassed and landed: the engines rest.
    resting: bool,
    /// Frames before a change of mode crosses over — clean's priming — and
    /// before the engines wake from rest; and how long clean's priming is.
    waiting: Option<usize>,
    waking: Option<usize>,
    prime: usize,
    mix: Smoother,
    feedback: Smoother,
    /// The detuned pair's spread in cents, and the delay in samples.
    detune: Smoother,
    delay: Smoother,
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
            engines: Engines::new(8_000.0),
            dry: Dry::new([0; 3]),
            mode: Mode::Tape,
            wanted: Mode::Tape,
            leaving: None,
            crossing: Smoother { value: 1.0, target: 1.0 },
            cross_step: 1.0,
            shift: 0.0,
            shift_target: 0.0,
            glide_a: 1.0,
            rate: 1.0,
            engaged: Smoother { value: 1.0, target: 1.0 },
            engage_step: 1.0,
            resting: false,
            waiting: None,
            waking: None,
            prime: 0,
            mix: Smoother::default(),
            feedback: Smoother::default(),
            detune: Smoother::default(),
            delay: Smoother::default(),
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
        let behind = Mode::ALL.map(|m| latency::inner_latency(m, fs) as u64);
        // Deep enough for the slowest mode's dry, and for the earliest a
        // grain or a join reaches behind it.
        let tape = latency::Shape::tape(fs);
        self.input = Ring::new(behind.iter().max().copied().unwrap_or(0) as usize + 4 * (tape.grain() + tape.reach));
        self.engines = Engines::new(fs);
        self.dry = Dry::new(behind);
        self.engage_step = 1.0 / (BYPASS_SECONDS * fs);
        self.cross_step = 1.0 / (MODE_SECONDS * fs);
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.prime = latency::prime_frames(fs);
        self.snap();
        self.reset();
    }

    /// Drop every tail and every history, and start the engines afresh. A
    /// change of mode under way — waiting or crossing — carries on from
    /// silence, as the mixer's lines waiting with it do through a panic, so
    /// the two stay in step; clean, waited for, primes on that silence.
    pub fn reset(&mut self) {
        self.input.clear();
        self.engines.clear();
        self.dry.clear();
        for mode in std::iter::once(self.mode).chain(self.leaving) {
            self.engines.start_fresh(mode, &self.input, self.rate);
        }
        let changing = self.waiting.filter(|_| self.wanted == Mode::Clean && !self.resting);
        let waking = self.waking.filter(|_| self.clean_involved());
        if let Some(wait) = changing.or(waking) {
            self.engines.prime_clean_fresh(self.rate, wait);
        }
    }

    /// Whether clean is sounding, leaving, or about to be crossed to.
    fn clean_involved(&self) -> bool {
        [Some(self.mode), self.leaving, Some(self.wanted)].contains(&Some(Mode::Clean))
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the shifter that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve();
        self.leaving = None;
        self.waiting = None;
        self.crossing.snap(1.0);
        if self.mode != self.wanted {
            self.mode = self.wanted;
            self.engines.start_fresh(self.mode, &self.input, self.rate);
        }
        self.shift = self.shift_target;
        self.rate = (self.shift / 12.0).exp2();
        for s in [&mut self.mix, &mut self.feedback, &mut self.detune, &mut self.delay, &mut self.engaged] {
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

    /// Session samples of delay at the current settings.
    #[must_use]
    pub fn latency(&self) -> usize {
        latency(&self.params, self.sample_rate)
    }

    /// The pitch now, in semitones, as the glide has it: what the panel's
    /// strip draws.
    #[must_use]
    pub fn shift_now(&self) -> f64 {
        self.shift
    }

    /// Take the effect out of the signal (`true`) or put it back, over the
    /// bypass fade. Bypassed, what comes out is the dry input delayed by
    /// the same latency, so the track never moves in time and nothing
    /// re-plans; the engines rest once the fade lands, and start again
    /// from the input's own history when it is put back.
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.engaged.target = if bypassed { 0.0 } else { 1.0 };
    }

    /// The controls' targets, settled once a block, the mode wanted among
    /// them; the change to it is moved on frame by frame (`change`), held
    /// [`prime_frames`] into clean.
    fn resolve(&mut self) {
        let p = self.params.map(f64::from);
        self.mix.target = p[PARAM_MIX] / 100.0;
        self.feedback.target = p[PARAM_FEEDBACK] / 100.0;
        self.detune.target = p[PARAM_DETUNE];
        self.delay.target = p[PARAM_DELAY] * self.sample_rate / 1000.0;
        self.shift_target = shift_of(&self.params);
        self.engines.keep_formants(keeps_formants(&self.params));
        let glide = p[PARAM_GLIDE].max(f64::from(GLIDE_FLOOR_MS)) / 1000.0;
        self.glide_a = 1.0 - (-1.0 / (glide * self.sample_rate)).exp();
        self.wanted = mode_of(&self.params);
    }

    /// Before each frame, a change of mode moved on: begun once the one
    /// crossing over now has landed, waited — into clean, while clean
    /// primes — and crossed to whatever mode is wanted when the wait runs
    /// out. Frame by frame, whatever steps the host runs the effect in, as
    /// the mixer's delay lines keep the very same rule (`DelayLine` in the
    /// engine), so a change and the tracks held back for it move together.
    #[inline]
    fn change(&mut self) {
        if self.leaving.is_some() || (self.waiting.is_none() && self.wanted == self.mode) {
            return;
        }
        let left = match self.waiting {
            Some(left) => left,
            None => {
                // The wait the panel tells the mix's lines to keep, worked
                // out the one way.
                let wait = latency::change_wait(&self.params, self.sample_rate);
                if wait > 0 && !self.resting {
                    self.engines.prime_clean(self.rate, wait);
                }
                wait
            }
        };
        if left > 0 {
            self.waiting = Some(left - 1);
            return;
        }
        self.waiting = None;
        if self.wanted != self.mode {
            self.leaving = Some(self.mode);
            self.mode = self.wanted;
            self.crossing.value = 0.0;
            self.crossing.target = 1.0;
            self.dry.change(&self.input, self.mode);
            if !self.resting {
                self.engines.start(self.mode, &self.input, self.rate);
            }
        }
    }

    /// At the top of a block, put back in the signal and resting: wake the
    /// engines — at once, or with clean involved, once it has primed, the
    /// dry going on meanwhile as it did while bypassed. Inside the effect
    /// alone, so a block's grain is fine.
    fn wake(&mut self) {
        if !self.resting || self.engaged.target == 0.0 {
            self.waking = None;
            return;
        }
        if self.waking.is_none() {
            let wait = if self.clean_involved() { self.prime } else { 0 };
            if wait > 0 {
                self.engines.prime_clean(self.rate, wait);
            }
            self.waking = Some(wait);
        }
        if self.waking == Some(0) {
            self.waking = None;
            self.resting = false;
            for mode in std::iter::once(self.mode).chain(self.leaving) {
                self.engines.start(mode, &self.input, self.rate);
            }
        }
    }

    /// Rewrite one block in place.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.resolve();
        self.wake();
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = self.process_sample(*l, *r);
        }
        if let Some(wait) = &mut self.waking {
            *wait = wait.saturating_sub(left.len());
        }
    }

    #[inline]
    fn process_sample(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.change();
        let controls = self.glide();
        let mix = self.mix.advance(self.host_a);
        // At rest the switch holds where it landed until the engines are
        // awake; then it fades in as ever.
        let engaged = if self.resting { 0.0 } else { self.engaged.advance_linear(self.engage_step) };
        if !self.resting && engaged == 0.0 && self.engaged.target == 0.0 {
            self.resting = true;
        }
        let resting = self.resting;
        // Engines start before a frame goes in, so each reads its first
        // instant where it should: see `Splicer::start`.
        let frame = [f64::from(left), f64::from(right)];
        self.input.push(frame[0], frame[1]);
        self.engines.remember(frame, self.rate);

        let mut dry = self.dry.now(&self.input, self.mode);
        let mut wet = if resting { dry } else { self.engines.next(self.mode, &self.input, frame, controls) };
        if let Some(leaving) = self.leaving {
            let f = self.crossing.advance_linear(self.cross_step);
            let dry_old = self.dry.leaving(&self.input, leaving);
            let wet_old = if resting { dry_old } else { self.engines.next(leaving, &self.input, frame, controls) };
            for c in 0..2 {
                dry[c] = f.mul_add(dry[c] - dry_old[c], dry_old[c]);
                wet[c] = f.mul_add(wet[c] - wet_old[c], wet_old[c]);
            }
            if f >= 1.0 {
                self.leaving = None;
            }
        }
        let amount = engaged * mix;
        (amount.mul_add(wet[0] - dry[0], dry[0]) as f32, amount.mul_add(wet[1] - dry[1], dry[1]) as f32)
    }

    /// Every glide one sample further: the pitch at the glide's own time,
    /// the harmonizer's controls at the house's.
    #[inline]
    fn glide(&mut self) -> Controls {
        let towards = self.shift_target - self.shift;
        if towards != 0.0 {
            self.shift = if towards.abs() < ARRIVED { self.shift_target } else { self.glide_a.mul_add(towards, self.shift) };
            self.rate = (self.shift / 12.0).exp2();
        }
        let a = self.host_a;
        let detune = self.detune.advance(a);
        Controls {
            rate: self.rate,
            spread: if detune == 0.0 { 1.0 } else { (detune / 1200.0).exp2() },
            feedback: self.feedback.advance(a),
            delay: self.delay.advance(a),
        }
    }
}
