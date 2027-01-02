//! The phase vocoder, for the shifts grains cannot make well: a note moved
//! a long way with its formants kept, and a take of chords moved whole.
//!
//! Each short frame's spectrum is cut at its peaks, each peak's region
//! moved up or down to the new frequency with its phase carried on at the
//! new speed (identity phase locking, Laroche and Dolson 1999), and the
//! frame's spectral envelope — its formants, a cepstrum's first few dozen
//! terms — put back where it was: the voice's throat stays the voice's
//! throat however far the pitch goes. Peaks are not periods, so a chord
//! moves as well as a voice does.
//!
//! Frames of 2048 at an eighth of that apart, the analysis and synthesis
//! windows both Hann; the output lines up with the input frame for frame,
//! with no delay to take out.

use std::f64::consts::TAU;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use super::Curve;

/// The frame, the hop and the envelope's cepstral terms.
pub(crate) const FRAME: usize = 2_048;
const HOP: usize = FRAME / 8;
const LIFTER: usize = 40;

struct Plans {
    forward: Arc<dyn Fft<f64>>,
    inverse: Arc<dyn Fft<f64>>,
}

/// `|X|`'s spectral envelope: the log spectrum smoothed by keeping its
/// cepstrum's first terms.
fn envelope(mag: &[f64], plans: &Plans, scratch: &mut [Complex<f64>]) -> Vec<f64> {
    let half = mag.len();
    for (k, c) in scratch.iter_mut().enumerate() {
        let bin = if k < half { k } else { FRAME - k };
        *c = Complex::new((mag[bin.min(half - 1)] + 1.0e-9).ln(), 0.0);
    }
    plans.inverse.process(scratch);
    for (k, c) in scratch.iter_mut().enumerate() {
        if k.min(FRAME - k) > LIFTER {
            *c = Complex::new(0.0, 0.0);
        }
    }
    plans.forward.process(scratch);
    (0..half).map(|k| (scratch[k].re / FRAME as f64).exp()).collect()
}

/// `x`'s frames `[from, to)` moved by the ratio `curve` asks, each frame's
/// envelope put back by as much as the curve keeps the formant. Silence is
/// read off either end of `x`, so a span at the very start is whole.
pub(crate) fn render(x: &[f32], curve: &Curve, (from, to): (usize, usize)) -> Vec<f32> {
    let mut planner = FftPlanner::<f64>::new();
    let plans = Plans { forward: planner.plan_fft_forward(FRAME), inverse: planner.plan_fft_inverse(FRAME) };
    let window: Vec<f64> = (0..FRAME).map(|i| 0.5 - 0.5 * (TAU * i as f64 / FRAME as f64).cos()).collect();
    let half = FRAME / 2 + 1;
    let omega: Vec<f64> = (0..half).map(|k| TAU * k as f64 * HOP as f64 / FRAME as f64).collect();
    let sample = |i: isize| usize::try_from(i).ok().and_then(|i| x.get(i)).map_or(0.0, |&v| f64::from(v));

    let first = from as isize - FRAME as isize;
    let len = to - from;
    let mut y = vec![0.0f64; len];
    let (mut last_phase, mut out_phase) = (vec![0.0f64; half], vec![0.0f64; half]);
    let mut buf = vec![Complex::new(0.0, 0.0); FRAME];
    let mut scratch = vec![Complex::new(0.0, 0.0); FRAME];
    let mut t = first;
    while t < to as isize {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(sample(t + i as isize) * window[i], 0.0);
        }
        plans.forward.process(&mut buf);
        let mag: Vec<f64> = buf[..half].iter().map(|z| z.norm()).collect();
        let phase: Vec<f64> = buf[..half].iter().map(|z| z.arg()).collect();
        let (ratio, keep) = curve.at((t + FRAME as isize / 2).max(0) as f64);
        let env = (keep > 0.0).then(|| envelope(&mag, &plans, &mut scratch));
        // The first frame starts the output's phases on the input's, so at
        // a ratio of one the vocoder gives back what it was given — and a
        // span fades in from the take with nothing to comb against.
        if t == first {
            for k in 0..half {
                last_phase[k] = phase[k] - omega[k];
                out_phase[k] = phase[k] - omega[k];
            }
        }
        // Each bin's frequency, radians a hop, from how far its phase
        // moved since the last frame.
        let heard: Vec<f64> = (0..half)
            .map(|k| {
                let moved = phase[k] - last_phase[k] - omega[k];
                omega[k] + moved - TAU * (moved / TAU).round()
            })
            .collect();
        last_phase.copy_from_slice(&phase);
        let peaks: Vec<usize> = (2..half - 2)
            .filter(|&k| mag[k] > mag[k - 1] && mag[k] > mag[k - 2] && mag[k] >= mag[k + 1] && mag[k] >= mag[k + 2])
            .collect();
        let (mut out_mag, mut new_phase, mut written) = (vec![0.0f64; half], vec![0.0f64; half], vec![false; half]);
        for (p, &peak) in peaks.iter().enumerate() {
            let lo = if p == 0 { 0 } else { (peaks[p - 1] + peak) / 2 + 1 };
            let hi = if p + 1 == peaks.len() { half - 1 } else { (peak + peaks[p + 1]) / 2 };
            let shift = ((ratio - 1.0) * peak as f64).round() as isize;
            let Some(moved) = usize::try_from(peak as isize + shift).ok().filter(|&m| m > 0 && m < half) else { continue };
            // The peak's phase carried on at its new frequency; its region
            // turned with it.
            let turn = out_phase[moved] + heard[peak] * ratio - phase[peak];
            for k in lo..=hi {
                let Some(to_bin) = usize::try_from(k as isize + shift).ok().filter(|&b| b < half) else { continue };
                let m = match &env {
                    Some(env) => mag[k] * (env[to_bin] / env[k]).powf(keep),
                    None => mag[k],
                };
                if !written[to_bin] || m > out_mag[to_bin] {
                    (out_mag[to_bin], new_phase[to_bin], written[to_bin]) = (m, phase[k] + turn, true);
                }
            }
        }
        for k in 0..half {
            // A bin nothing landed in keeps turning at its own speed.
            out_phase[k] = if written[k] { new_phase[k] } else { out_phase[k] + omega[k] };
            buf[k] = Complex::from_polar(out_mag[k], out_phase[k]);
        }
        for k in half..FRAME {
            buf[k] = buf[FRAME - k].conj();
        }
        plans.inverse.process(&mut buf);
        for (i, b) in buf.iter().enumerate() {
            if let Some(slot) = usize::try_from(t + i as isize - from as isize).ok().filter(|&s| s < len) {
                y[slot] += b.re / FRAME as f64 * window[i];
            }
        }
        t += HOP as isize;
    }
    // Two Hann windows an eighth of a frame apart sum to three.
    let level = HOP as f64 / (FRAME as f64 * 3.0 / 8.0);
    y.iter().map(|&v| (v * level) as f32).collect()
}
