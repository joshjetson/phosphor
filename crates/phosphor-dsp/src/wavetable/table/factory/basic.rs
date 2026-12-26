//! The first eight tables: the shapes every synth starts from and the
//! classic sweeps between them.

use std::f64::consts::{PI, TAU};

use phosphor_plugin::wavetable::{Wavetable, HARMONICS};
use rustfft::num_complex::Complex;

use super::{drawn, pulse, saw, series, sine, square, sweep, triangle};
use crate::wavetable::table::build::{from_harmonics, Harmonics};

/// Sine, triangle, saw, square: the four shapes every synth starts from.
pub(super) fn basic_shapes(name: &str, _count: usize) -> Wavetable {
    let frames = [series(|n| if n == 1 { sine(1.0) } else { Complex::new(0.0, 0.0) }), series(triangle), series(saw), series(square)];
    from_harmonics(name, &frames, true)
}

/// From a sine to a full saw, one harmonic arriving after another, spaced
/// evenly in octaves so the sweep brightens at an even rate to the ear.
pub(super) fn sine_to_saw(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = (HARMONICS as f64).powf(t);
        series(|n| saw(n) * (reach - n as f64 + 1.0).clamp(0.0, 1.0))
    });
    from_harmonics(name, &frames, true)
}

/// From a saw to a square as the even harmonics fade out.
pub(super) fn saw_to_square(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| series(|n| saw(n) * (1.0 - t) + square(n) * t));
    from_harmonics(name, &frames, true)
}

/// A square narrowing to a thin pulse: width 50 % down to 2 %.
pub(super) fn pulse_narrow(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let width = 0.5 - 0.48 * t;
        series(|n| pulse(n, width))
    });
    from_harmonics(name, &frames, true)
}

/// A sine driven through a sine-shaped folder, the drive rising from a
/// plain sine to eight folds.
pub(super) fn sine_fold(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let drive = 1.0 + 7.0 * t;
        (PI / 2.0 * drive * (TAU * phase).sin()).sin()
    })
}

/// An organ's drawbars pulled one after another: sixteen registrations of
/// the first eight harmonics, from the fundamental alone to all out.
pub(super) fn drawbars(name: &str, _count: usize) -> Wavetable {
    // Each row is a registration, harmonics 1 to 8, each 0 (in) to 8 (out).
    const SETS: [[u8; 8]; 16] = [
        [8, 0, 0, 0, 0, 0, 0, 0],
        [8, 8, 0, 0, 0, 0, 0, 0],
        [8, 8, 8, 0, 0, 0, 0, 0],
        [8, 6, 8, 4, 0, 0, 0, 0],
        [8, 8, 8, 8, 0, 0, 0, 0],
        [8, 0, 8, 0, 6, 0, 0, 0],
        [8, 4, 8, 0, 6, 0, 4, 0],
        [8, 8, 8, 6, 4, 0, 0, 0],
        [8, 8, 6, 8, 0, 6, 0, 0],
        [8, 6, 8, 6, 8, 6, 0, 0],
        [8, 8, 8, 8, 6, 6, 4, 4],
        [6, 8, 8, 6, 8, 4, 6, 4],
        [8, 8, 8, 8, 8, 6, 6, 6],
        [8, 4, 8, 4, 8, 4, 8, 6],
        [8, 8, 8, 8, 8, 8, 6, 8],
        [8, 8, 8, 8, 8, 8, 8, 8],
    ];
    // A drawbar's step is 3 dB, out to nothing at 0.
    let level = |bar: u8| if bar == 0 { 0.0 } else { 10f64.powf(-3.0 * f64::from(8 - bar) / 20.0) };
    let frames: Vec<Harmonics> =
        SETS.iter().map(|set| series(|n| if n <= set.len() { sine(level(set[n - 1])) } else { Complex::new(0.0, 0.0) })).collect();
    from_harmonics(name, &frames, true)
}

/// Odd harmonics only, with a bright band sweeping up through them: the
/// hollow, clarinet-like colour of a square, made to talk.
pub(super) fn hollow_sweep(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let centre = 3.0 * 20f64.powf(t);
        series(|n| {
            if n.is_multiple_of(2) {
                return Complex::new(0.0, 0.0);
            }
            let distance = (n as f64 / centre).ln();
            sine((1.0 + 6.0 * (-distance * distance * 4.0).exp()) / n as f64)
        })
    });
    from_harmonics(name, &frames, true)
}

/// A resonant sweep in the way of phase-distortion synths: a cosine at
/// `r` times the note, restarted every cycle under a falling window, `r`
/// rising from 1 to 16 — the sound of a resonant filter's peak moving up,
/// with no filter.
pub(super) fn resonance(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let ratio = 16f64.powf(t);
        (1.0 - phase) * (TAU * ratio * phase).cos()
    })
}
