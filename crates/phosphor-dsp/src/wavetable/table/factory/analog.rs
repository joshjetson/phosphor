//! Tables after analog circuits, worked out exactly rather than recorded:
//! a ladder filter opening on a saw and on a square (the filter's response
//! at each harmonic, so the frame is what the filter would leave of the
//! wave), an edge rounded by a capacitor, octaves stacked, a triangle
//! skewing into a saw, and hard sync.

use std::f64::consts::TAU;

use phosphor_plugin::wavetable::Wavetable;
use rustfft::num_complex::Complex;

use super::{drawn, saw, series, square, sweep};
use crate::wavetable::table::build::from_harmonics;

/// The ladder's feedback: a strong resonance, short of the 4 at which the
/// ladder rings on its own.
const LADDER_FEEDBACK: f64 = 2.8;

/// A four-pole ladder low-pass at harmonic `n`, its cutoff at harmonic
/// `cutoff`, the passband at unity: `(1 + k) / ((1 + jn/fc)⁴ + k)`.
fn ladder(n: usize, cutoff: f64) -> Complex<f64> {
    let pole = Complex::new(1.0, n as f64 / cutoff);
    Complex::new(1.0 + LADDER_FEEDBACK, 0.0) / (pole.powi(4) + LADDER_FEEDBACK)
}

/// `wave` through the ladder, the cutoff rising from the second harmonic's
/// neighbourhood (1.5) to past the top, evenly in octaves.
fn ladder_sweep(name: &str, count: usize, wave: fn(usize) -> Complex<f64>) -> Wavetable {
    let frames = sweep(count, |t| {
        let cutoff = 1.5 * 200f64.powf(t);
        series(|n| wave(n) * ladder(n, cutoff))
    });
    from_harmonics(name, &frames, true)
}

/// A saw through a resonant ladder as it opens.
pub(super) fn ladder_saw(name: &str, count: usize) -> Wavetable {
    ladder_sweep(name, count, saw)
}

/// A square through a resonant ladder as it opens.
pub(super) fn ladder_square(name: &str, count: usize) -> Wavetable {
    ladder_sweep(name, count, square)
}

/// A saw whose edge a capacitor rounds: a one-pole roll-off whose corner
/// moves from the second harmonic to the sixty-fourth.
pub(super) fn soft_saw(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let corner = 2.0 * 32f64.powf(t);
        series(|n| saw(n) / Complex::new(1.0, n as f64 / corner))
    });
    from_harmonics(name, &frames, true)
}

/// A saw, then a saw an octave up joining it, then one two octaves up:
/// the organ-like stack of an octave divider.
pub(super) fn saw_octaves(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let (up1, up2) = ((2.0 * t).min(1.0), (2.0 * t - 1.0).clamp(0.0, 1.0));
        series(|n| {
            let mut a = saw(n);
            if n.is_multiple_of(2) {
                a += saw(n / 2) * up1;
            }
            if n.is_multiple_of(4) {
                a += saw(n / 4) * up2;
            }
            a
        })
    });
    from_harmonics(name, &frames, true)
}

/// A triangle whose peak slides from the middle of the cycle to its end,
/// skewing it into a saw.
pub(super) fn tri_to_saw(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let peak = 0.5 + 0.49 * t;
        if phase < peak { 2.0 * phase / peak - 1.0 } else { 1.0 - 2.0 * (phase - peak) / (1.0 - peak) }
    })
}

/// How far a synced oscillator runs ahead of the one restarting it: from
/// level with it to seven and a half times as fast. Not eight: a whole
/// ratio is no sync at all, only the slave wave an octave-and-a-bit up,
/// all of whose harmonics leave the band at the top of the keyboard; a
/// half-turn cut keeps the reset's whole series, the sound of sync.
fn sync_ratio(t: f64) -> f64 {
    1.0 + 6.5 * t
}

/// A saw restarted every cycle of the note, running faster and faster.
pub(super) fn sync_saw(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| 2.0 * (sync_ratio(t) * phase).fract() - 1.0)
}

/// A square restarted every cycle of the note.
pub(super) fn sync_square(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| if (sync_ratio(t) * phase).fract() < 0.5 { 1.0 } else { -1.0 })
}

/// A sine restarted every cycle of the note: smooth until it is cut.
pub(super) fn sync_sine(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| (TAU * sync_ratio(t) * phase).sin())
}
