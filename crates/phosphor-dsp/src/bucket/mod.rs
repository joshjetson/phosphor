//! A bucket-brigade delay line: a queue of a fixed number of stages, moved
//! one stage per tick of a clock that a control voltage sets.
//!
//! # What makes it a bucket brigade and not a delay with a moving read
//!
//! The delay is a *transit time*: how long the clock took to tick the
//! queue's length after a sample went in. So the pitch a sample comes out at
//! is the clock's rate when it left over its rate when it entered, and a
//! knob or an LFO moving the clock is a glide, never a click — the clock's
//! record (see [`clock`]) is what every read is placed by. And the line
//! *samples*: it holds each value for one tick, so a slow clock darkens the
//! sound with the hold's droop and folds anything above half its rate back
//! down, as the hardware does.
//!
//! # Two ways to compute one thing
//!
//! * **Tick by tick** — each tick of the clock reads the input at the
//!   instant the sample it releases went in (a windowed-sinc read between
//!   samples) and puts the step of the hold in at the tick's own fractional
//!   instant as a band-limited step. This is the hold, the droop and the
//!   aliasing exactly, and it costs one read and one step per tick.
//! * **Smoothly** — once the clock runs past [`ENTER_SMOOTH`] ticks a
//!   sample, the hold is under 0.05 dB of droop at 20 kHz, its images lie
//!   beyond four times the rate (where the reconstruction filter and the
//!   kernel have already removed them) and nothing above half the clock
//!   exists to fold. The line is then a pure time-varying delay, and one
//!   read a sample at the instant the clock's record names is the same
//!   answer. A clock in the megahertz — a half-millisecond delay — would
//!   otherwise cost forty ticks a sample.
//!
//! The smooth read has one more condition: the pitch. A clock that has just
//! leapt up plays the queue back faster than it went in, and past about
//! twice as fast the top of the band is pushed beyond what the rate can
//! hold. Tick by tick, the band-limited steps take it off, as the
//! hardware's reconstruction filter did; a bare read would fold it back
//! down. So while the clock at the exit runs more than [`MOST_SMOOTH_PITCH`]
//! times the clock at the entry, the line stays tick by tick, whatever the
//! clock's speed — for one transit at most, after a leap.
//!
//! Both read the same record, so both compute the same transit time and
//! the same pitch. The handover has hysteresis and a [`FADE_SECONDS`]
//! crossfade whose two gains sum to exactly one, since the line runs inside
//! a feedback loop and an equal-power fade would lift the loop's gain. The
//! cost is bounded: at most [`ENTER_SMOOTH`] ticks a sample, except during
//! a handover the clock outruns, which is bounded by the shortest delay.
//!
//! # Where the kernel's reach goes
//!
//! A read between samples needs [`REACH`] samples after the instant it
//! reads, and a band-limited step is complete [`REACH`] samples after it is
//! put in. So the clock's record runs [`LEAD`] samples ahead of the audio:
//! the steps of the ticks at the newest instant land in outputs up to
//! [`REACH`] back, and the sample handed out is the one just completed. The
//! delay a caller asks for is the delay it gets, and nothing is reported as
//! latency; the only cost is that a control voltage takes effect [`LEAD`]
//! samples later — 62 µs at the doubled rate.

mod clock;
#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use crate::clock_kernel::{add_step, read_split, Kernel, KERNEL, REACH};
use clock::Clock;

/// How far the clock's record runs ahead of the audio, in samples.
const LEAD: usize = REACH;

/// The shortest delay the line can give, in samples: the read's reach, the
/// lead and a sample to spare. Reached only below a 22 kHz internal rate.
const SHORTEST: f64 = (LEAD + REACH + 2) as f64;

/// Ticks per sample above which the line hands over to the smooth read,
/// and below which it comes back. Four times the rate either side of the
/// exactness argument, with room between the two so a clock sitting on the
/// line does not flap.
const ENTER_SMOOTH: f64 = 4.5;
const LEAVE_SMOOTH: f64 = 3.5;

/// The fastest the queue may play back, against how fast it went in, for
/// the smooth read to stand in for the ticks: the anti-alias filter leaves
/// nothing above 18 kHz, and twice that is still inside what the slowest
/// rate the line runs at can hold. The way back allows a little more, so a
/// sweep sitting on the limit does not flap.
const MOST_SMOOTH_PITCH: f64 = 2.0;
const LEAVE_SMOOTH_PITCH: f64 = 2.4;

/// How long a handover between the two takes.
const FADE_SECONDS: f64 = 0.005;

/// The charge each transfer leaves behind: a two-tap smear in the tick
/// domain, `(1 − ε)·now + ε·before`, so the loss follows the clock as it
/// does in the hardware — 1 dB down at half the clock, nothing at the
/// bottom. Its group delay, ε ticks, is put into the smooth read too, so the
/// two ways of computing the line agree on the timing.
pub(crate) const CARRY: f64 = 0.054_374_5;

/// The ring the steps of the hold wait in: a power of two past the two
/// reaches and the lead.
const HOLD: usize = 32;

/// One bucket-brigade line.
pub(crate) struct Bucket {
    /// The queue's length, in ticks.
    stages: f64,
    /// The input, one entry per sample, read between samples at each
    /// sample's entry instant.
    history: Vec<f64>,
    mask: usize,
    clock: Clock,
    /// The absolute index of the newest input.
    now: usize,
    /// The longest delay the ring holds, in samples.
    longest: f64,

    // Tick by tick.
    hold: [f64; HOLD],
    pending: [f64; HOLD],
    word: f64,
    carried: f64,
    tick_entry: usize,

    // Smoothly.
    smooth_entry: usize,

    /// Where the handover is: 0 tick by tick, 1 smooth.
    fade: f64,
    fade_step: f64,
    #[cfg(test)]
    pub(crate) force_ticks: bool,
}

impl Bucket {
    /// A line of `stages` ticks with room for `ring` samples of history — a
    /// power of two. Allocates, once; the shared kernel is forced here too,
    /// so the audio thread only ever reads it.
    pub(crate) fn new(stages: usize, ring: usize, rate: f64) -> Self {
        LazyLock::force(&KERNEL);
        let mut line = Self {
            stages: stages as f64,
            history: vec![0.0; ring],
            mask: ring - 1,
            clock: Clock::new(ring),
            now: 0,
            longest: (ring - 4 * HOLD) as f64,
            hold: [0.0; HOLD],
            pending: [0.0; HOLD],
            word: 0.0,
            carried: 0.0,
            tick_entry: 0,
            smooth_entry: 0,
            fade: 0.0,
            fade_step: 0.0,
            #[cfg(test)]
            force_ticks: false,
        };
        line.set_rate(rate);
        line.reset(line.longest.min(rate * 0.01));
        line
    }

    /// The rate the line runs at, for its handover time. Allocates nothing.
    pub(crate) fn set_rate(&mut self, rate: f64) {
        self.fade_step = 1.0 / (FADE_SECONDS * rate.max(1.0));
    }

    /// Empty the queue, with its clock steady at `delay` samples. Bounded:
    /// one pass over the ring.
    pub(crate) fn reset(&mut self, delay: f64) {
        let step = self.step(delay);
        self.history.fill(0.0);
        self.now = 0;
        self.clock.reset(LEAD, step);
        self.hold = [0.0; HOLD];
        self.pending = [0.0; HOLD];
        self.word = 0.0;
        self.carried = 0.0;
        self.tick_entry = 0;
        self.smooth_entry = 0;
        self.fade = if step > ENTER_SMOOTH { 1.0 } else { 0.0 };
    }

    /// Ticks per sample for a delay of `delay` samples, held inside what
    /// the line can give. `max` then `min` so a NaN lands on the shortest.
    #[inline]
    fn step(&self, delay: f64) -> f64 {
        self.stages / delay.max(SHORTEST).min(self.longest)
    }

    /// One sample in, one out: `x` enters, and what leaves is the line's
    /// output at a clock set for `delay` samples. `bend` is what the stages
    /// do to each value they carry — applied per tick, so its harmonics
    /// fold at the clock as the hardware's do.
    #[inline]
    pub(crate) fn tick(&mut self, x: f64, delay: f64, bend: impl Fn(f64) -> f64) -> f64 {
        self.now = self.now.wrapping_add(1);
        self.history[self.now & self.mask] = if x.abs() < 1.0e-30 { 0.0 } else { x };
        let (before, after) = self.clock.advance(self.step(delay));

        let rate = after - before;
        // The clock now over the clock when what leaves now went in, at the
        // last entry either way of computing the line read.
        let entry = if self.fade > 0.0 { self.smooth_entry } else { self.tick_entry };
        let pitch = rate / (self.clock.at(entry.wrapping_add(1)) - self.clock.at(entry)).max(1.0e-9);
        let smooth = self.fade > 0.0;
        let fast = rate > ENTER_SMOOTH || (smooth && rate >= LEAVE_SMOOTH);
        let held = pitch <= MOST_SMOOTH_PITCH || (smooth && pitch <= LEAVE_SMOOTH_PITCH);
        let smooth = fast && held;
        #[cfg(test)]
        let smooth = smooth && !self.force_ticks;
        let was = self.fade;
        self.fade = if smooth { (was + self.fade_step).min(1.0) } else { (was - self.fade_step).max(0.0) };
        if was >= 1.0 && self.fade < 1.0 {
            self.start_ticks(after, &bend);
        } else if was <= 0.0 && self.fade > 0.0 {
            self.smooth_entry = self.tick_entry;
        }

        let ticked = if self.fade < 1.0 { self.ticks(before, after, &bend) } else { 0.0 };
        let smoothed = if self.fade > 0.0 { self.smooth(&bend) } else { 0.0 };
        (smoothed - ticked).mul_add(self.fade, ticked)
    }

    /// The input at absolute instant `index + frac`, read between samples.
    #[inline]
    fn read_at(&self, index: usize, frac: f64) -> f64 {
        let kernel: &Kernel = &KERNEL;
        let (ceil, ago) = if frac > 0.0 { (index.wrapping_add(1), 1.0 - frac) } else { (index, 0.0) };
        read_split(&self.history, self.mask, ceil.wrapping_add(REACH), ago, kernel)
    }

    /// Every tick between the clock's last two entries: each releases the
    /// sample that entered the queue's length earlier — taken at the middle
    /// of its stage, so the hold is centred on the delay — and steps the
    /// hold to it at the tick's own instant. Then the output completed this
    /// sample.
    #[inline]
    fn ticks(&mut self, before: f64, after: f64, bend: &impl Fn(f64) -> f64) -> f64 {
        let kernel: &Kernel = &KERNEL;
        // One division a sample rather than one a tick.
        let per_tick = 1.0 / (after - before);
        let newest = self.now.wrapping_add(LEAD);
        let mut tick = before.floor() + 1.0;
        while tick <= after {
            let ago = (after - tick) * per_tick;
            let (index, frac) = self.clock.find(self.tick_entry, tick - self.stages + 0.5);
            self.tick_entry = index;
            let value = bend(self.read_at(index, frac));
            let word = (1.0 - CARRY).mul_add(value, CARRY * self.carried);
            self.carried = value;
            let delta = word - self.word;
            self.word = word;
            if delta != 0.0 {
                add_step(&mut self.pending, HOLD - 1, newest.wrapping_sub(REACH), ago, delta, kernel);
            }
            tick += 1.0;
        }
        self.hold[newest & (HOLD - 1)] = self.word;
        let out = self.now & (HOLD - 1);
        let y = self.hold[out] + self.pending[out];
        self.pending[out] = 0.0;
        y
    }

    /// Pick the tick-by-tick line up where the smooth one is: the hold
    /// already at the value the smooth read gives, nothing pending. Its
    /// first few outputs are that value while the crossfade has it at
    /// almost nothing.
    fn start_ticks(&mut self, after: f64, bend: &impl Fn(f64) -> f64) {
        self.tick_entry = self.smooth_entry;
        let (index, frac) = self.clock.find(self.tick_entry, after.floor() - self.stages + 0.5);
        self.tick_entry = index;
        let value = bend(self.read_at(index, frac));
        self.carried = value;
        self.word = value;
        self.hold = [value; HOLD];
        self.pending = [0.0; HOLD];
    }

    /// The line as a pure delay: the input at the instant the clock stood
    /// the queue's length (and the carry's delay) before where it stands
    /// for this output.
    #[inline]
    fn smooth(&mut self, bend: &impl Fn(f64) -> f64) -> f64 {
        let target = self.clock.at(self.now) - self.stages - CARRY;
        let (index, frac) = self.clock.find(self.smooth_entry, target);
        self.smooth_entry = index;
        bend(self.read_at(index, frac))
    }
}
