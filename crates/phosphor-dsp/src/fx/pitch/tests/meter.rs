//! The instruments the pitch shifter is measured with.
//!
//! * **Pitch**: the parabolic peak of a 65 536-point Hann spectrum, which
//!   spans well over eight periods of the lowest partial measured (the
//!   house measurement note), near the partial asked about.
//! * **Off-band energy**: everything more than 1.5% away from every wanted
//!   partial, against the wanted energy. The control is the ideal — the
//!   exactly shifted synthetic signal — through the same meter, because a
//!   chord's partials leak into each other's skirts even when nothing is
//!   wrong.
//! * **Timing**: where a click lands.

use rustfft::{num_complex::Complex, FftPlanner};
use std::f64::consts::TAU;

/// Points in the spectrum.
pub(super) const N: usize = 65_536;

/// The power spectrum of the last `N` samples of `y`, under a Hann window.
pub(super) fn power(y: &[f32]) -> Vec<f64> {
    assert!(y.len() >= N, "a spectrum needs {N} samples, had {}", y.len());
    let seg = &y[y.len() - N..];
    let mut buf: Vec<Complex<f64>> = seg
        .iter()
        .enumerate()
        .map(|(i, &v)| Complex::new(f64::from(v) * (0.5 - 0.5 * (TAU * i as f64 / N as f64).cos()), 0.0))
        .collect();
    FftPlanner::new().plan_fft_forward(N).process(&mut buf);
    buf[..N / 2].iter().map(Complex::norm_sqr).collect()
}

/// The frequency of the strongest peak within 3% of `near`, placed between
/// bins by a parabola through the log magnitudes.
pub(super) fn peak_hz(spectrum: &[f64], near: f64, fs: f64) -> f64 {
    peak_hz_within(spectrum, near, 0.03, fs)
}

/// The same within `span` of `near`, as a fraction: for a partial with
/// another close beside it.
pub(super) fn peak_hz_within(spectrum: &[f64], near: f64, span: f64, fs: f64) -> f64 {
    let centre = near * N as f64 / fs;
    let (lo, hi) = (((centre * (1.0 - span)) as usize).max(2), ((centre * (1.0 + span)) as usize + 2).min(spectrum.len() - 2));
    let k = (lo..hi).max_by(|&a, &b| spectrum[a].total_cmp(&spectrum[b])).unwrap_or(lo);
    let (a, b, c) = (spectrum[k - 1].sqrt().ln(), spectrum[k].sqrt().ln(), spectrum[k + 1].sqrt().ln());
    let offset = 0.5 * (a - c) / (a - 2.0 * b + c);
    (k as f64 + offset) * fs / N as f64
}

/// How far `got` is from `want`, in cents.
pub(super) fn cents(got: f64, want: f64) -> f64 {
    1200.0 * (got / want).log2()
}

/// The energy more than 1.5% from every wanted partial, against the energy
/// within it, in dB. Lower is cleaner.
pub(super) fn off_band_db(spectrum: &[f64], wanted: &[f64], fs: f64) -> f64 {
    let total: f64 = spectrum.iter().sum();
    let mut inside = 0.0;
    let mut counted = vec![false; spectrum.len()];
    for &f in wanted {
        let k = f * N as f64 / fs;
        for (i, seen) in counted.iter_mut().enumerate().take(((k * 1.015) as usize + 2).min(spectrum.len())).skip((k * 0.985) as usize) {
            if !*seen {
                *seen = true;
                inside += spectrum[i];
            }
        }
    }
    10.0 * ((total - inside).max(1.0e-30) / inside.max(1.0e-30)).log10()
}

/// Where a click lands: the first sample past half its peak.
pub(super) fn onset(y: &[f32]) -> Option<usize> {
    let top = y.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    (top > 0.0).then(|| y.iter().position(|v| v.abs() >= 0.5 * top)).flatten()
}
