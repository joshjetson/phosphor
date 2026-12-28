//! Pitch Shifter 1: a track, a bus or the whole mix moved up or down, in
//! the analogue way — exact pitch from a resampler, as a tape played faster
//! or slower, with its length put back.
//!
//! ```text
//! in ─┬─ ↑2 ring ─┬─ dry, read at the mode's latency ─────────────────────┐
//!     │           └─ glide(st) → r ─ tape: splices read at r ─ ↓2 ────────┤ mix → out
//!     └─ (the other modes, in their stages)                               ┘
//! ```
//!
//! # What it keeps from the rest of the house
//!
//! Every control glides per sample: the pitch in semitones at the glide's
//! own time, the gains at the house's. A mode change crosses over in 20 ms.
//! The latency is constant within a mode and declared, and the dry is read
//! at exactly that latency through the same filters the wet passes, so a
//! half mix at no shift is the input twice in time, never a slap. Every
//! schedule counts samples from the effect's own start, so a render cut
//! into any blocks is the same render to the bit.

mod latency;
mod params;
mod ring;
mod search;
mod sounds;
mod splice;
#[cfg(test)]
mod tests;

pub use latency::{latency, mode_latency};
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use crate::glide::{Smoother, SMOOTH_SECONDS};
use crate::oversample::Decimator;
use latency::Shape;
use ring::Ring;
use splice::Splicer;

/// How long the bypass takes to cross over: the mixer's own bypass fade, so
/// a pitch shifter switches as every other slot does.
pub const BYPASS_SECONDS: f64 = 0.008;

/// How long a change of mode takes to cross over.
const MODE_SECONDS: f64 = 0.020;

/// A shift this close to its target has arrived: the glide lands on it
/// exactly, so a shift back to none is a ratio of exactly one.
const ARRIVED: f64 = 1.0e-9;

/// The pitch shifter.
pub struct PitchShifter {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    /// The input at the inner rate, which every mode reads.
    input: Ring,
    tape: Splicer,
    /// Inner samples behind the write head each mode's dry is read.
    behind: [u64; 3],
    /// The mode sounding, and the one it is crossing over from.
    mode: Mode,
    leaving: Option<Mode>,
    crossing: Smoother,
    cross_step: f64,
    /// The dry paths' way out of the inner rate: the mode sounding's, and
    /// the one it is crossing over from.
    dry: [Decimator; 2],
    dry_leaving: [Decimator; 2],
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
            tape: Splicer::new(Shape::tape(48_000.0), 0),
            behind: [0; 3],
            mode: Mode::Tape,
            leaving: None,
            crossing: Smoother { value: 1.0, target: 1.0 },
            cross_step: 1.0,
            dry: [Decimator::new(); 2],
            dry_leaving: [Decimator::new(); 2],
            shift: 0.0,
            shift_target: 0.0,
            glide_a: 1.0,
            rate: 1.0,
            engaged: Smoother { value: 1.0, target: 1.0 },
            engage_step: 1.0,
            resting: false,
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
        self.behind = Mode::ALL.map(|m| latency::inner_latency(m, fs) as u64);
        let tape = Shape::tape(fs);
        // Deep enough for the slowest mode's dry, and for the earliest a
        // grain or a join reaches behind it.
        let deepest = self.behind.iter().max().copied().unwrap_or(0) as usize;
        self.input = Ring::new(deepest + 4 * (tape.grain() + tape.reach));
        self.tape = Splicer::new(tape, latency::inner_latency(Mode::Tape, fs));
        self.engage_step = 1.0 / (BYPASS_SECONDS * fs);
        self.cross_step = 1.0 / (MODE_SECONDS * fs);
        self.host_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.snap();
        self.reset();
    }

    /// Drop every tail and every history, and start the engines afresh.
    pub fn reset(&mut self) {
        self.input.clear();
        self.dry = [Decimator::new(); 2];
        self.dry_leaving = [Decimator::new(); 2];
        self.leaving = None;
        self.crossing.snap(1.0);
        self.start(self.mode);
    }

    /// Take every glide straight to its target: a session load sets the
    /// controls before the effect is in a slot, and the first block should
    /// be the shifter that was saved rather than the factory one gliding
    /// towards it.
    pub fn snap(&mut self) {
        self.resolve();
        if self.mode != mode_of(&self.params) {
            self.mode = mode_of(&self.params);
            self.start(self.mode);
        }
        self.leaving = None;
        self.crossing.snap(1.0);
        self.shift = self.shift_target;
        self.rate = (self.shift / 12.0).exp2();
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

    /// The controls' targets, settled once a block, and a change of mode
    /// begun — or held until the one crossing over now has landed.
    fn resolve(&mut self) {
        let p = &self.params;
        self.mix.target = f64::from(p[PARAM_MIX]) / 100.0;
        self.shift_target = shift_of(p);
        let glide = f64::from(p[PARAM_GLIDE].max(GLIDE_FLOOR_MS)) / 1000.0;
        self.glide_a = 1.0 - (-1.0 / (glide * self.sample_rate)).exp();
        let wanted = mode_of(p);
        if wanted != self.mode && self.leaving.is_none() {
            self.leaving = Some(self.mode);
            self.mode = wanted;
            self.crossing.value = 0.0;
            self.crossing.target = 1.0;
            self.dry_leaving = self.dry;
            self.dry = self.primed_dry(wanted);
            if !self.resting {
                self.start(wanted);
            }
        }
    }

    /// Start a mode's engine reading the input from now.
    fn start(&mut self, mode: Mode) {
        match mode {
            Mode::Tape => self.tape.start(&self.input, self.rate),
            Mode::Harmonizer | Mode::Clean => {}
        }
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
        self.glide();
        let engaged = self.engaged.advance_linear(self.engage_step);
        let mix = self.mix.advance(self.host_a);
        let resting = engaged == 0.0 && self.engaged.target == 0.0;
        if resting != self.resting {
            self.resting = resting;
            if !resting {
                self.start(self.mode);
                self.leaving.into_iter().for_each(|m| self.start(m));
            }
        }
        // Engines start before a frame goes in, so each reads its first
        // instant where it should: see `Splicer::start`.
        self.input.push(f64::from(left), f64::from(right));

        let mut dry = Self::dry_of(&self.input, self.behind[self.mode as usize], &mut self.dry);
        let mut wet = if resting { dry } else { self.wet(self.mode, dry) };
        if let Some(leaving) = self.leaving {
            let f = self.crossing.advance_linear(self.cross_step);
            let dry_old = Self::dry_of(&self.input, self.behind[leaving as usize], &mut self.dry_leaving);
            let wet_old = if resting { dry_old } else { self.wet(leaving, dry_old) };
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

    /// The pitch one sample further along its glide.
    #[inline]
    fn glide(&mut self) {
        let towards = self.shift_target - self.shift;
        if towards != 0.0 {
            self.shift = if towards.abs() < ARRIVED { self.shift_target } else { self.glide_a.mul_add(towards, self.shift) };
            self.rate = (self.shift / 12.0).exp2();
        }
    }

    /// A mode's wet, one frame. `dry` stands in for the modes whose engines
    /// come in later stages.
    #[inline]
    fn wet(&mut self, mode: Mode, dry: [f64; 2]) -> [f64; 2] {
        match mode {
            Mode::Tape => self.tape.next(&self.input, self.rate, 1.0),
            Mode::Harmonizer | Mode::Clean => dry,
        }
    }

    /// The input `behind` inner samples late, through the same filters the
    /// wet passes, so at no shift the two are the same signal.
    #[inline]
    fn dry_of(input: &Ring, behind: u64, down: &mut [Decimator; 2]) -> [f64; 2] {
        let first = input.written() as i64 - behind as i64 - 2;
        [0, 1].map(|c| down[c].downsample(input.at(c, first), input.at(c, first + 1)))
    }

    /// A dry path's way out for a mode, its history already full, so it
    /// starts mid-signal rather than from silence.
    fn primed_dry(&self, mode: Mode) -> [Decimator; 2] {
        let mut down = [Decimator::new(); 2];
        let newest = self.input.written() as i64 - self.behind[mode as usize] as i64 - 2;
        for k in (0..16).rev() {
            let first = newest - 2 * k;
            for (c, d) in down.iter_mut().enumerate() {
                d.downsample(self.input.at(c, first), self.input.at(c, first + 1));
            }
        }
        down
    }
}
