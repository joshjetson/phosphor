//! The sample clock: where the signal becomes twelve-bit words and the words
//! become a staircase again.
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
//! host samples apiece.

use std::sync::LazyLock;

use crate::word::quantize;

/// How far the kernel reaches either side of its centre, in samples at the
/// doubled rate.
pub(super) const REACH: usize = 6;
/// Taps the kernel spans.
const TAPS: usize = 2 * REACH;
/// Kernel positions tabulated per sample. Read by linear interpolation
/// between neighbours, which is good to −94 dB at this spacing.
const PHASES: usize = 256;
/// The Kaiser window's shape: 90 dB of stopband at this length.
const KAISER_BETA: f64 = 9.0;
/// Integration steps per table position when the step table is built.
const SUBSTEPS: usize = 16;
/// The machine stores twelve bits.
const WORD_BITS: u32 = 12;
/// The ring every per-sample history lives in: a power of two, comfortably
/// more than the two reaches of history the reader and the hold need.
const RING: usize = 32;
const MASK: usize = RING - 1;

/// The two tables, built once per process and shared by every converter.
/// [`VintageSampler::new`](super::VintageSampler::new) forces them, so the
/// first build happens where a sampler is made and never on the audio
/// thread.
pub(super) static KERNEL: LazyLock<Kernel> = LazyLock::new(Kernel::new);

pub(super) struct Kernel {
    /// Row `p` is the reader's taps for a tick `p / PHASES` of a sample ago.
    read: Vec<[f64; TAPS]>,
    /// Row `p` is the band-limited step's correction for a tick `p / PHASES`
    /// of a sample ago, at the outputs from [`REACH`] samples back onwards.
    step: Vec<[f64; TAPS]>,
}

impl Kernel {
    /// Build both tables. Allocates, once, through [`KERNEL`].
    fn new() -> Self {
        let reach = REACH as f64;
        let mut read = vec![[0.0; TAPS]; PHASES + 1];
        for (p, row) in read.iter_mut().enumerate() {
            let ago = p as f64 / PHASES as f64;
            for (k, tap) in row.iter_mut().enumerate() {
                *tap = shape(reach + ago - (k + 1) as f64);
            }
            // Exact unity at DC for every position: a fractional read of a
            // constant is that constant, not a ripple at the clock.
            let sum: f64 = row.iter().sum();
            row.iter_mut().for_each(|tap| *tap /= sum);
        }

        // The step's correction is the running integral of the kernel minus
        // the ideal step. Integrated on a fine grid by the trapezoid rule and
        // normalised so it returns exactly to zero at the far reach.
        let fine = PHASES * SUBSTEPS;
        let points = 2 * REACH * fine;
        let mut integral = vec![0.0; points + 1];
        let dt = 1.0 / fine as f64;
        let mut a = shape(-reach);
        for i in 1..=points {
            let b = shape(-reach + i as f64 * dt);
            integral[i] = integral[i - 1] + 0.5 * (a + b) * dt;
            a = b;
        }
        let total = integral[points];
        let mut step = vec![[0.0; TAPS]; PHASES + 1];
        for (p, row) in step.iter_mut().enumerate() {
            for (k, value) in row.iter_mut().enumerate() {
                // The output `k` places after the first one the step can
                // touch sits `k + ago − REACH` samples after the tick, and
                // `ago` is under one: the outputs from REACH on hold the new
                // word and the ones before it the old, at every position in
                // a row — including the last row, where `t` lands exactly on
                // zero and testing its sign would put the step a whole
                // sample early for the ticks that read it.
                let index = k * fine + p * SUBSTEPS;
                let ideal = if k >= REACH { 1.0 } else { 0.0 };
                *value = integral[index] / total - ideal;
            }
        }
        Self { read, step }
    }
}

/// The kernel itself: a sinc cut at half the doubled rate, under a Kaiser
/// window [`REACH`] samples wide each way.
fn shape(t: f64) -> f64 {
    let reach = REACH as f64;
    if t.abs() >= reach {
        return 0.0;
    }
    let x = std::f64::consts::PI * t;
    let sinc = if x.abs() < 1e-12 { 1.0 } else { x.sin() / x };
    let r = t / reach;
    sinc * bessel_i0(KAISER_BETA * (1.0 - r * r).sqrt()) / bessel_i0(KAISER_BETA)
}

/// The modified Bessel function of the first kind, order zero, by its
/// series — only ever called while the tables are built.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = 0.5 * x;
    for k in 1..64 {
        term *= half / k as f64;
        let add = term * term;
        sum += add;
        if add < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// Interpolate one row of a table between its two neighbouring positions.
#[inline]
fn row(table: &[[f64; TAPS]], ago: f64, k: usize) -> f64 {
    let at = ago * PHASES as f64;
    let p = (at as usize).min(PHASES - 1);
    let frac = at - p as f64;
    let (a, b) = (table[p][k], table[p + 1][k]);
    frac.mul_add(b - a, a)
}

/// One channel's converter: the history it samples from, the word it is
/// holding, and the staircase it is building.
pub(super) struct Converter {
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
    pub(super) fn new() -> Self {
        Self {
            history: [0.0; RING],
            hold: [0.0; RING],
            pending: [0.0; RING],
            pos: 0,
            phase: 0.0,
            word: 0.0,
        }
    }

    pub(super) fn clear(&mut self) {
        *self = Self::new();
    }

    /// One sample at the doubled rate in, one sample of the reconstructed
    /// staircase out, [`REACH`] × 2 samples later.
    ///
    /// `step` is the clock's advance per sample, in periods: the clock over
    /// the doubled rate, at most one, so a sample holds at most one tick.
    #[inline]
    pub(super) fn tick(&mut self, x: f64, step: f64, kernel: &Kernel) -> f64 {
        let n = self.pos;
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            // How long ago, in samples, the tick fell: within this sample.
            let ago = (self.phase / step).min(1.0);

            // The word: the signal REACH samples before the tick, read
            // between samples from the history up to the one before this.
            let mut sum = 0.0;
            for k in 0..TAPS {
                let tap = row(&kernel.read, ago, k);
                sum = tap.mul_add(self.history[n.wrapping_sub(k + 1) & MASK], sum);
            }
            let word = quantize(sum, WORD_BITS);
            let delta = word - self.word;
            self.word = word;

            // The step, band-limited, spread over the outputs it touches.
            if delta != 0.0 {
                for k in 0..TAPS {
                    let at = n.wrapping_sub(REACH).wrapping_add(k) & MASK;
                    self.pending[at] = row(&kernel.step, ago, k).mul_add(delta, self.pending[at]);
                }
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
}
