//! Reading a stream between its samples: a windowed-sinc interpolator cut
//! into phases, and the history it reads.
//!
//! One construction for every reader of inter-sample peaks — the house
//! true-peak meter and the limiter's detector — so the two describe the same
//! waveform with the same kind of filter, and the limiter can hold its
//! output under exactly what the meter will read. Each filter is
//! `TAPS × PHASES` points of a sinc cutting at the original Nyquist, under a
//! window, centred between two taps so that the phases land at the points
//! `(k + ½) / PHASES` of the way between two samples; each phase is scaled to
//! pass a steady level unchanged.

use std::f64::consts::PI;

/// `PHASES` filters of `TAPS` taps, newest sample first: phase `k` reads
/// the point `(k + ½) / PHASES` of a sample after the sample
/// `(TAPS·PHASES − 1) / (2·PHASES) − ½ − k / PHASES` back — for the meter's
/// 12 × 4, the interval that starts six samples back.
#[must_use]
pub(crate) fn phases<const TAPS: usize, const PHASES: usize>(window: impl Fn(usize, usize) -> f64) -> [[f32; TAPS]; PHASES] {
    let len = TAPS * PHASES;
    let centre = (len - 1) as f64 / 2.0;
    let tap = |n: usize| {
        let x = (n as f64 - centre) / PHASES as f64;
        let sinc = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) };
        sinc * window(n, len)
    };
    let mut out = [[0.0f32; TAPS]; PHASES];
    for (k, phase) in out.iter_mut().enumerate() {
        let taps: Vec<f64> = (0..TAPS).map(|j| tap(j * PHASES + k)).collect();
        let sum: f64 = taps.iter().sum();
        for (slot, t) in phase.iter_mut().zip(taps) {
            *slot = (t / sum) as f32;
        }
    }
    out
}

/// BS.1770-4's window: a Hann over the filter's length, sampled at the
/// middle of each tap.
#[must_use]
pub(crate) fn hann(n: usize, len: usize) -> f64 {
    0.5 - 0.5 * (std::f64::consts::TAU * (n as f64 + 0.5) / len as f64).cos()
}

/// A Kaiser window of shape `beta`: the one whose stopband a single number
/// sets, which is why the limiter's long detector uses it.
#[must_use]
pub(crate) fn kaiser(beta: f64) -> impl Fn(usize, usize) -> f64 {
    move |n, len| {
        let centre = (len - 1) as f64 / 2.0;
        let r = (n as f64 - centre) / (centre + 0.5);
        bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / bessel_i0(beta)
    }
}

/// The zeroth-order modified Bessel function of the first kind, by its
/// power series: fifty terms are far past f64's precision for any β a
/// window uses.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..50 {
        term *= (x / 2.0) / f64::from(k);
        sum += term * term;
    }
    sum
}

/// The largest sum of a phase's tap magnitudes: no input under `a` can come
/// out of any phase over `a` times this, which lets a reader prove a stretch
/// of quiet input cannot make a peak without filtering it.
#[must_use]
pub(crate) fn largest_gain<const TAPS: usize, const PHASES: usize>(phases: &[[f32; TAPS]; PHASES]) -> f32 {
    phases.iter().map(|p| p.iter().map(|t| f64::from(t.abs())).sum::<f64>()).fold(0.0, f64::max) as f32
}

/// The last `N` samples of one channel, newest first, as one contiguous
/// slice.
///
/// Written twice — at the head and a window later — so a filter's dot
/// product runs over a plain slice the compiler can vectorise, rather than a
/// wrapping index it cannot (the oversampler's trick).
#[derive(Debug, Clone)]
pub(crate) struct History<const N: usize> {
    buf: Box<[f32]>,
    at: usize,
}

impl<const N: usize> History<N> {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self { buf: vec![0.0; 2 * N].into_boxed_slice(), at: 0 }
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
        self.at = 0;
    }

    #[inline]
    pub(crate) fn push(&mut self, sample: f32) {
        self.at = if self.at == 0 { N - 1 } else { self.at - 1 };
        self.buf[self.at] = sample;
        self.buf[self.at + N] = sample;
    }

    /// The last `N` samples, the newest first — as an array, so a filter
    /// reading it knows its length and checks no index.
    #[inline]
    #[must_use]
    pub(crate) fn window(&self) -> &[f32; N] {
        &self.buf[self.at..self.at + N].as_chunks::<N>().0[0]
    }
}

/// Partial sums a dot product keeps: four four-wide vector registers.
const LANES: usize = 16;

/// A dot product on sixteen partial sums, in plain multiplies and adds.
///
/// Sixteen independent sums break the chain of additions each waiting for
/// the last and map onto four vector registers, enough to keep a core's
/// adders busy. Not `mul_add`: where a processor has no fused multiply-add
/// the library call it becomes costs more than the whole filter, and
/// choosing it only where there is one would make a render differ between
/// machines. The summation order is this function's own, so a reader that
/// must reproduce an older reading to the bit (the meter) sums in order
/// instead.
#[inline]
#[must_use]
pub(crate) fn dot(h: &[f32], window: &[f32]) -> f32 {
    let n = h.len().min(window.len());
    let (h, window) = (&h[..n], &window[..n]);
    let mut acc = [0.0f32; LANES];
    let mut chunks_h = h.chunks_exact(LANES);
    let mut chunks_w = window.chunks_exact(LANES);
    for (a, b) in chunks_h.by_ref().zip(chunks_w.by_ref()) {
        for k in 0..LANES {
            acc[k] += a[k] * b[k];
        }
    }
    let tail: f32 = chunks_h.remainder().iter().zip(chunks_w.remainder()).map(|(a, b)| a * b).sum();
    let mut width = LANES;
    while width > 1 {
        width /= 2;
        for k in 0..width {
            acc[k] += acc[k + width];
        }
    }
    acc[0] + tail
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every phase passes a steady level unchanged, whatever the window.
    #[test]
    fn every_phase_passes_dc() {
        for p in phases::<12, 4>(hann) {
            assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        }
        for p in phases::<128, 4>(kaiser(9.0)) {
            assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }

    /// The history reads newest first, and the fast dot agrees with the
    /// plain one.
    #[test]
    fn the_history_reads_newest_first_and_the_dot_adds_up() {
        let mut h = History::<4>::new();
        for s in [1.0, 2.0, 3.0, 4.0, 5.0] {
            h.push(s);
        }
        assert_eq!(*h.window(), [5.0, 4.0, 3.0, 2.0]);
        let a: Vec<f32> = (0..19).map(|i| i as f32 * 0.25).collect();
        let b: Vec<f32> = (0..19).map(|i| 1.0 - i as f32 * 0.1).collect();
        let plain: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!((dot(&a, &b) - plain).abs() < 1e-4);
    }

    /// A Kaiser window is one at its centre and falls towards its ends.
    #[test]
    fn the_kaiser_window_is_shaped() {
        let w = kaiser(9.0);
        assert!((w(63, 128) - w(64, 128)).abs() < 1e-12, "symmetric about the centre");
        assert!(w(63, 128) > 0.99 && w(0, 128) < 0.01);
        assert!((bessel_i0(0.0) - 1.0).abs() < 1e-15);
    }
}
