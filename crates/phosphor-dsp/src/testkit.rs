//! Measurements the crate's tests share: a level, one frequency's amplitude,
//! and the instantaneous frequency of a tone and what moves it.
//!
//! Moved here out of the delay's tests, where the tape's tests already
//! borrowed them, so the organ's Leslie measures its Doppler with the same
//! instrument the delay measures its wow with, rather than a second copy.

use std::f64::consts::{PI, TAU};

pub(crate) fn peak(x: &[f32]) -> f64 {
    x.iter().map(|v| f64::from(v.abs())).fold(0.0, f64::max)
}

pub(crate) fn rms(x: &[f32]) -> f64 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / x.len() as f64).sqrt()
}

/// The frequency of a steady tone to a few parts in a million: the time
/// between its first and last upward zero crossings, each placed within its
/// sample by interpolation, over the whole cycles between them. (Counting
/// crossings instead is only as exact as one crossing in the window.)
pub(crate) fn crossing_hz(x: &[f32], fs: f64) -> f64 {
    let crossings: Vec<f64> = x
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(i, pair)| i as f64 + f64::from(pair[0] / (pair[0] - pair[1])))
        .collect();
    let (first, last) = (crossings[0], crossings[crossings.len() - 1]);
    (crossings.len() - 1) as f64 * fs / (last - first)
}

/// The amplitude of one frequency in a window, by a single DFT bin.
///
/// No FFT crate: one bin is all any of these measurements ask for, and a
/// Hann window keeps a neighbouring tone out of the answer.
pub(crate) fn tone_amplitude(x: &[f32], hz: f64, fs: f64) -> f64 {
    let n = x.len();
    if n == 0 {
        return 0.0;
    }
    let (mut re, mut im, mut norm) = (0.0f64, 0.0f64, 0.0f64);
    for (index, sample) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * index as f64 / n as f64).cos();
        let phase = TAU * hz * index as f64 / fs;
        let v = f64::from(*sample) * w;
        re += v * phase.cos();
        im -= v * phase.sin();
        norm += w;
    }
    2.0 * (re * re + im * im).sqrt() / norm.max(1.0)
}

/// The instantaneous frequency of a tone, by quadrature demodulation.
///
/// Zero-crossing intervals are the obvious estimator and they are not good
/// enough here: at 5 kHz and 48 kHz there are nine samples in a cycle, and
/// the interpolated crossing carries a quarter of a percent of noise —
/// which is the same size as the wow being measured. Mixing the tone down
/// to baseband against its own carrier, low-passing hard, and
/// differentiating the unwrapped phase leaves a noise floor at the
/// arithmetic's own precision.
///
/// Answers the deviation from the carrier, per sample, as a fraction.
pub(crate) fn fm_deviation(x: &[f32], carrier_hz: f64, fs: f64) -> Vec<f64> {
    // A one-pole at 120 Hz on each quadrature arm: well above the fastest
    // modulation being looked for and well below the carrier.
    let a = 1.0 - (-TAU * 120.0 / fs).exp();
    let (mut i_state, mut q_state) = (0.0f64, 0.0f64);
    let mut phases = Vec::with_capacity(x.len());
    for (n, sample) in x.iter().enumerate() {
        let phase = TAU * carrier_hz * n as f64 / fs;
        let v = f64::from(*sample);
        i_state += (v * phase.cos() - i_state) * a;
        q_state += (-v * phase.sin() - q_state) * a;
        phases.push(q_state.atan2(i_state));
    }
    let mut unwrapped = Vec::with_capacity(phases.len());
    let mut offset = 0.0f64;
    for pair in phases.windows(2) {
        let mut step = pair[1] - pair[0];
        if step > PI {
            step -= TAU;
        } else if step < -PI {
            step += TAU;
        }
        offset += step;
        unwrapped.push(offset);
    }
    // The derivative, as a fraction of the carrier.
    unwrapped
        .windows(2)
        .map(|pair| (pair[1] - pair[0]) * fs / TAU / carrier_hz)
        .collect()
}

/// How far below everything else a tone's aliasing sits, in decibels: the
/// energy at frequencies that are not harmonics of any of `fundamentals`
/// (one for a plain tone, one a voice for a detuned stack), below
/// `band_hz`, against the whole signal's.
///
/// One FFT of the whole window under a Kaiser window of β 20, whose side
/// lobes are some 190 dB down, so a strong harmonic's skirt never passes
/// for an alias; every bin within [`HARMONIC_SKIRT`] of a harmonic counts as
/// that harmonic, and within it of nothing as DC. A steady tone and a
/// window of a power-of-two length.
pub(crate) fn alias_db(x: &[f32], fundamentals: &[f64], fs: f64, band_hz: f64) -> f64 {
    use rustfft::num_complex::Complex;
    let n = x.len();
    let window = kaiser(n, 20.0);
    let mut buffer: Vec<Complex<f64>> =
        x.iter().zip(&window).map(|(&v, &w)| Complex::new(f64::from(v) * w, 0.0)).collect();
    rustfft::FftPlanner::new().plan_fft_forward(n).process(&mut buffer);
    let bin_hz = fs / n as f64;
    let (mut total, mut alias) = (0.0f64, 0.0f64);
    for (bin, value) in buffer.iter().enumerate().take(n / 2).skip(1) {
        let power = value.norm_sqr();
        total += power;
        let hz = bin as f64 * bin_hz;
        // The skirt of whatever offset there is is DC, not an alias.
        let direct = bin as f64 <= HARMONIC_SKIRT;
        let harmonic = direct || fundamentals.iter().any(|&f0| {
            let nearest = (hz / f0).round().max(1.0) * f0;
            ((hz - nearest) / bin_hz).abs() <= HARMONIC_SKIRT
        });
        if !harmonic && hz < band_hz {
            alias += power;
        }
    }
    10.0 * (alias.max(1.0e-300) / total.max(1.0e-300)).log10()
}

/// Bins either side of a harmonic that [`alias_db`] counts as the harmonic:
/// the Kaiser window's main lobe is six and a half bins wide each way.
const HARMONIC_SKIRT: f64 = 8.0;

/// How far under the signal its offset sits, in decibels: the mean under
/// the same Kaiser window as [`alias_db`], whose side lobes keep a part
/// cycle at either end from passing for an offset, against the RMS.
pub(crate) fn dc_db(x: &[f32]) -> f64 {
    let window = kaiser(x.len(), 20.0);
    let weighed: f64 = x.iter().zip(&window).map(|(&v, &w)| f64::from(v) * w).sum();
    let mean = weighed / window.iter().sum::<f64>();
    20.0 * (mean.abs() / rms(x).max(1.0e-300)).log10()
}

/// A Kaiser window of `n` points.
fn kaiser(n: usize, beta: f64) -> Vec<f64> {
    use crate::resample::bessel_i0;
    let norm = bessel_i0(beta);
    (0..n)
        .map(|i| {
            let r = 2.0 * i as f64 / (n - 1) as f64 - 1.0;
            bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / norm
        })
        .collect()
}

/// Three seconds of what an insert effect is put on, at `fs`: two seconds
/// of a chord of saws with a little noise under it, at a mix level (peaks
/// near −12 dBFS), then a second of silence for the tail to die in. What
/// the effects' sound checks play through every sound.
pub(crate) fn chord_program(fs: f64) -> Vec<f32> {
    let n = 3 * fs as usize;
    (0..n)
        .map(|i| {
            if i >= 2 * fs as usize {
                return 0.0;
            }
            let t = i as f64 / fs;
            let saw = |hz: f64| 2.0 * (hz * t).fract() - 1.0;
            let chord = (saw(110.0) + saw(164.8) + saw(220.0) + saw(277.2)) / 4.0;
            (0.22 * chord + 0.02 * crate::noise::white_noise(i as u64)) as f32
        })
        .collect()
}

/// How loud a stretch is in four places across the band, in dB: what
/// tells two of an effect's sounds apart.
pub(crate) fn band_print(x: &[f32], fs: f64) -> [f64; 4] {
    [150.0, 600.0, 2_400.0, 8_000.0].map(|hz| 20.0 * (tone_amplitude(x, hz, fs) + 1.0e-9).log10())
}

/// How much of a track sits at one rate, by a single DFT bin.
pub(crate) fn track_component(track: &[f64], hz: f64, fs: f64) -> f64 {
    let n = track.len();
    if n < 16 {
        return 0.0;
    }
    let mean = track.iter().sum::<f64>() / n as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (index, value) in track.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * index as f64 / n as f64).cos();
        let phase = TAU * hz * index as f64 / fs;
        re += (value - mean) * w * phase.cos();
        im -= (value - mean) * w * phase.sin();
    }
    2.0 * (re * re + im * im).sqrt() / (n as f64 * 0.5)
}
