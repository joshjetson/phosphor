//! Reading a signal at an instant between samples, and putting a step into
//! one at such an instant: the two halves of every clock that is not the
//! host's grid.
//!
//! Shared by the vintage sampler's converter, whose sample clock runs at
//! 2.5 × its bandwidth, and the bucket-brigade line, whose clock is a
//! control voltage. Moved here out of the converter unchanged, coefficient
//! for coefficient and in the same summation order, which is why the
//! vintage sampler renders bit for bit as it did before.
//!
//! * **Sampling** reads the signal *between* samples, through a
//!   windowed-sinc interpolator, so a value is the signal at the tick and not
//!   at the nearest host sample ([`read`]).
//! * **A hold** puts each step of a staircase in at its own fractional
//!   instant as a band-limited step (a BLEP): the ideal step plus a short
//!   precomputed correction ([`add_step`]), so the
//!   staircase carries no images above what the rate can hold, and none
//!   fold back.
//!
//! Both use one kernel, a Kaiser-windowed sinc reaching [`REACH`] samples
//! either side: flat to within 0.001 dB up to 0.22 of the rate it runs at,
//! and 90 dB down from 0.75 of it, which is where anything that would fold
//! back into the audible band lives. Its cost is [`REACH`] samples of delay
//! each way.

use std::sync::LazyLock;

/// How far the kernel reaches either side of its centre, in samples.
pub(crate) const REACH: usize = 6;
/// Taps the kernel spans.
pub(crate) const TAPS: usize = 2 * REACH;
/// Kernel positions tabulated per sample. Read by linear interpolation
/// between neighbours, which is good to −94 dB at this spacing.
const PHASES: usize = 256;
/// The Kaiser window's shape: 90 dB of stopband at this length.
const KAISER_BETA: f64 = 9.0;
/// Integration steps per table position when the step table is built.
const SUBSTEPS: usize = 16;

/// The two tables, built once per process and shared by every clock. The
/// effects that use them force them where they are made, so the first build
/// happens there and never on the audio thread.
pub(crate) static KERNEL: LazyLock<Kernel> = LazyLock::new(Kernel::new);

pub(crate) struct Kernel {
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

/// The kernel itself: a sinc cut at half the rate, under a Kaiser window
/// [`REACH`] samples wide each way.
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

/// The two tabulated positions either side of `ago`, and how far between
/// them it falls. Worked out once for a whole row rather than once a tap:
/// the taps are then interpolated by exactly the same arithmetic, so what
/// comes out is the same to the bit, for a third of the work.
#[inline]
fn rows(table: &[[f64; TAPS]], ago: f64) -> (&[f64; TAPS], &[f64; TAPS], f64) {
    let at = ago * PHASES as f64;
    let p = (at as usize).min(PHASES - 1);
    (&table[p], &table[p + 1], at - p as f64)
}

/// Read a ring between samples: the signal `REACH + ago` samples before
/// slot `before`, from the slots before it. One reader for the converter's
/// words, the vintage sampler's dry line and the bucket-brigade's samples.
#[inline]
pub(crate) fn read(ring: &[f64], mask: usize, before: usize, ago: f64, kernel: &Kernel) -> f64 {
    let (a, b, frac) = rows(&kernel.read, ago);
    let mut sum = 0.0;
    for k in 0..TAPS {
        sum = frac.mul_add(b[k] - a[k], a[k]).mul_add(ring[before.wrapping_sub(k + 1) & mask], sum);
    }
    sum
}

/// [`read`] on four running sums rather than one.
///
/// The single sum is twelve multiply-adds each waiting on the last — a
/// chain the processor cannot overlap — and the bucket brigade reads up to
/// five times a sample on each line. Four sums break the chain, as the
/// oversampler's dot product does. The order of the additions changes, so
/// the result differs from [`read`] in its last bits, which is why the
/// vintage sampler, whose sound was fixed with [`read`], keeps it.
#[inline]
pub(crate) fn read_split(ring: &[f64], mask: usize, before: usize, ago: f64, kernel: &Kernel) -> f64 {
    let (a, b, frac) = rows(&kernel.read, ago);
    let mut sums = [0.0f64; 4];
    for k in 0..TAPS {
        let tap = frac.mul_add(b[k] - a[k], a[k]);
        sums[k % 4] = tap.mul_add(ring[before.wrapping_sub(k + 1) & mask], sums[k % 4]);
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

/// [`read_split`] on a stereo pair of rings read at the same instant: the
/// taps interpolated once for both, each side summed exactly as
/// [`read_split`] sums it, so each comes out the same to the bit.
#[inline]
pub(crate) fn read_pair(rings: [&[f64]; 2], mask: usize, before: usize, ago: f64, kernel: &Kernel) -> [f64; 2] {
    let (a, b, frac) = rows(&kernel.read, ago);
    let mut sums = [[0.0f64; 4]; 2];
    for k in 0..TAPS {
        let tap = frac.mul_add(b[k] - a[k], a[k]);
        let at = before.wrapping_sub(k + 1) & mask;
        for (sum, ring) in sums.iter_mut().zip(rings) {
            sum[k % 4] = tap.mul_add(ring[at], sum[k % 4]);
        }
    }
    sums.map(|s| (s[0] + s[1]) + (s[2] + s[3]))
}

/// Put a step of `delta`, `ago` of a sample before the output at slot
/// `first + REACH`, into a ring of corrections as a band-limited step: the
/// correction spread over the [`TAPS`] outputs from slot `first` on. One
/// hold for the converter's words and the bucket-brigade's.
#[inline]
pub(crate) fn add_step(pending: &mut [f64], mask: usize, first: usize, ago: f64, delta: f64, kernel: &Kernel) {
    let (a, b, frac) = rows(&kernel.step, ago);
    for k in 0..TAPS {
        let at = first.wrapping_add(k) & mask;
        pending[at] = frac.mul_add(b[k] - a[k], a[k]).mul_add(delta, pending[at]);
    }
}
