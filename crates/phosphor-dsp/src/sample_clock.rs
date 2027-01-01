//! The sample clock: where the signal becomes words and the words become a
//! staircase again.
//!
//! Moved here out of the vintage sampler, whose twelve-bit converter it is
//! — word for word the same arithmetic, so it renders as it did — so the
//! saturator's bit-crusher samples on the same exact clock: a crush whose
//! aliasing is the ideal sampler's, in tune, rather than the host grid's.
//!
//! # Why the clock is not the host's grid
//!
//! The machine's clock runs at 2.5 × the bandwidth — 25 kHz at the factory
//! setting — and that is almost never a whole fraction of the rate the
//! session runs at. The easy build holds each word for a whole number of
//! host samples, and that moves every edge of the staircase by up to a
//! sample: the error is a pattern that repeats at the beat between the two
//! clocks, and it comes out as tones that are in tune with nothing. The
//! study measured a 5 kHz tone through a plugin built that way with its
//! stray tones at −30 dBc, and different ones at every host rate.
//!
//! So both edges are placed at the exact fractional instant the machine's
//! clock ticks:
//!
//! * **Sampling** reads the pre-filtered signal *between* samples, through a
//!   windowed-sinc interpolator, so a word is the signal at the tick and not
//!   at the nearest host sample.
//! * **The hold** puts each step of the staircase in at its own fractional
//!   instant as a band-limited step (a BLEP): the ideal step plus a short
//!   precomputed correction, so the staircase carries no images above what
//!   the doubled rate can hold, and none fold back.
//!
//! Both use one kernel, a Kaiser-windowed sinc reaching [`REACH`] samples
//! either side at the doubled rate: flat to within 0.001 dB up to 0.22 of
//! that rate — past the widest bandwidth at any host rate — and 90 dB down
//! from 0.75 of it, which is where anything that would fold back into the
//! audible band lives. Its cost is [`REACH`] samples of delay each way, three
//! host samples apiece. The kernel and its tables are
//! [`crate::clock_kernel`]'s, shared with the bucket-brigade line.

use crate::clock_kernel::{add_step, read, Kernel, REACH, TAPS};
use crate::word::quantize_steps;

/// The ring every per-sample history lives in: a power of two, comfortably
/// more than the two reaches of history the reader and the hold need.
const RING: usize = 32;
const MASK: usize = RING - 1;

/// The dry line's ring: a power of two with room for the longest delay the
/// dry ever needs — the converter's two reaches and half the slowest clock's
/// period at the fastest rate supported, 37.6 samples at 192 kHz — plus the
/// reader's own taps.
const LINE: usize = 64;
/// The longest delay the line can be asked for, in samples.
const LINE_MOST: f64 = (LINE - TAPS - 1) as f64;

/// A fixed-size delay read between samples, for the dry side of `mix`: it
/// waits exactly as long as the converter holds the wet, fractions and all,
/// and glides with the clock without a click because the read moves
/// smoothly between samples.
pub(crate) struct Line {
    ring: [f64; LINE],
    pos: usize,
}

impl Line {
    pub(crate) fn new() -> Self {
        Self { ring: [0.0; LINE], pos: 0 }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// Whether the ring holds nothing but zeros: every read is silence
    /// wherever the head is.
    pub(crate) fn is_silent(&self) -> bool {
        self.ring.iter().all(|&s| s == 0.0)
    }

    /// Write `x` and read the signal `delay` samples ago — at least
    /// [`REACH`], at most [`LINE_MOST`].
    #[inline]
    pub(crate) fn tick(&mut self, x: f64, delay: f64, kernel: &Kernel) -> f64 {
        let n = self.pos;
        self.ring[n] = x;
        self.pos = (n + 1) & (LINE - 1);
        let back = delay.clamp(REACH as f64, LINE_MOST) - REACH as f64;
        let whole = back.floor();
        // A read of REACH back needs nothing newer than the sample before
        // this one, which is where the taps start.
        read(&self.ring, LINE - 1, n.wrapping_sub(whole as usize), back - whole, kernel)
    }
}

/// One channel's converter: the history it samples from, the word it is
/// holding, and the staircase it is building.
pub(crate) struct Converter {
    /// The pre-filtered signal, one entry per sample at the doubled rate.
    history: [f64; RING],
    /// The held word at each sample, before its steps are smoothed.
    hold: [f64; RING],
    /// The band-limited corrections waiting to be added to the hold.
    pending: [f64; RING],
    /// Where sample `n` lives in all three rings.
    pos: usize,
    /// How far through the current clock period, in periods.
    phase: f64,
    /// The word on the converter's output.
    word: f64,
}

impl Converter {
    pub(crate) fn new() -> Self {
        Self {
            history: [0.0; RING],
            hold: [0.0; RING],
            pending: [0.0; RING],
            pos: 0,
            phase: 0.0,
            word: 0.0,
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }

    /// One sample at the doubled rate in, one sample of the reconstructed
    /// staircase out, [`REACH`] × 2 samples later.
    ///
    /// `step` is the clock's advance per sample, in periods: the clock over
    /// the doubled rate, at most one, so a sample holds at most one tick.
    /// `steps` is the word's levels a unit (2048 for twelve bits, see
    /// [`quantize_steps`]), or `None` for a word as fine as the arithmetic.
    #[inline]
    pub(crate) fn tick(&mut self, x: f64, step: f64, steps: Option<f64>, kernel: &Kernel) -> f64 {
        let n = self.pos;
        if self.turn(step) {
            // How long ago, in samples, the tick fell: within this sample.
            let ago = (self.phase / step).min(1.0);

            // The word: the signal REACH samples before the tick, read
            // between samples from the history up to the one before this.
            let sampled = read(&self.history, MASK, n, ago, kernel);
            let word = steps.map_or(sampled, |steps| quantize_steps(sampled, steps));
            let delta = word - self.word;
            self.word = word;

            // The step, band-limited, spread over the outputs it touches.
            if delta != 0.0 {
                add_step(&mut self.pending, MASK, n.wrapping_sub(REACH), ago, delta, kernel);
            }
        }
        self.history[n] = x;
        self.hold[n] = self.word;

        // The output REACH samples back is complete: nothing still to come
        // can reach it.
        let out_at = n.wrapping_sub(REACH) & MASK;
        let y = self.hold[out_at] + self.pending[out_at];
        self.pending[out_at] = 0.0;
        self.pos = (n + 1) & MASK;
        y
    }

    /// One sample of the clock's turn, `step` periods on: whether it ticked
    /// within the sample.
    #[inline]
    fn turn(&mut self, step: f64) -> bool {
        self.phase += step;
        if self.phase < 1.0 {
            return false;
        }
        self.phase -= 1.0;
        true
    }

    /// Whether the converter holds nothing: every ring empty and the word
    /// at zero, so silence in is silence out and the rings are the same
    /// wherever their head is. Only the clock still turns.
    pub(crate) fn is_silent(&self) -> bool {
        self.word == 0.0 && [&self.history, &self.hold, &self.pending].iter().all(|ring| ring.iter().all(|&s| s == 0.0))
    }

    /// One sample of silence while [`Self::is_silent`]: the clock turns as
    /// [`Self::tick`] turns it; a tick samples a zero and holds a zero, so
    /// nothing else moves.
    #[inline]
    pub(crate) fn idle(&mut self, step: f64) {
        self.turn(step);
    }
}
