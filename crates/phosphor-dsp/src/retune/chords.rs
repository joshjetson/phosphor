//! Telling a take of chords from a voice.
//!
//! A chord has a period too: C, E and G are the fourth, fifth and sixth
//! harmonics of the C two octaves under the C, so the pitch heard in a
//! chord is a note nobody played, clear enough to pass for a voice. What
//! gives it away is that the note is missing: at that pitch there is
//! nothing, and the sound begins a harmonic or more above it.
//! A voice's own pitch always sounds — its first harmonic is never far
//! under its loudest — so a take whose pitch is mostly a harmonic with no
//! sound at the bottom is chords.

use std::f64::consts::TAU;

use rustfft::num_complex::Complex;
use rustfft::FftPlanner;

use super::Contour;

/// The frame listened to at each look, and how many hops apart the looks
/// are: about one every 20 ms of a take's voiced stretches.
const FRAME: usize = 4_096;
const EVERY: usize = 8;
/// The harmonics listened for, and how far under the loudest of them the
/// lowest one that sounds may be, dB.
const HARMONICS: usize = 8;
const SOUNDS_DB: f64 = -30.0;
/// At least this many looks, and this share of them missing the pitch's
/// own harmonic, are chords.
const LEAST_LOOKS: usize = 10;
const CHORD_SHARE: f64 = 0.6;

/// Whether `mono`, whose pitch is `contour`, plays chords.
pub(crate) fn chords(mono: &[f32], contour: &Contour) -> bool {
    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(FRAME);
    let window: Vec<f64> = (0..FRAME).map(|i| 0.5 - 0.5 * (TAU * i as f64 / FRAME as f64).cos()).collect();
    let (mut looks, mut missing) = (0usize, 0usize);
    let mut buf = vec![Complex::new(0.0, 0.0); FRAME];
    for (k, &hz) in contour.hz.iter().enumerate().step_by(EVERY) {
        let centre = k * contour.hop;
        if hz <= 0.0 || centre < FRAME / 2 || centre + FRAME / 2 > mono.len() {
            continue;
        }
        for (i, b) in buf.iter_mut().enumerate() {
            *b = Complex::new(f64::from(mono[centre - FRAME / 2 + i]) * window[i], 0.0);
        }
        fft.process(&mut buf);
        let bin = f64::from(hz) * FRAME as f64 / contour.rate;
        // Each harmonic's loudest bin within a quarter of the pitch of it.
        let level = |h: usize| {
            let (a, b) = ((bin * (h as f64 - 0.25)).floor() as usize, (bin * (h as f64 + 0.25)).ceil() as usize);
            (a..=b.min(FRAME / 2)).map(|i| buf[i].norm()).fold(0.0, f64::max)
        };
        let levels: Vec<f64> = (1..=HARMONICS).filter(|&h| bin * h as f64 <= FRAME as f64 / 2.0 - 1.0).map(level).collect();
        let loudest = levels.iter().copied().fold(0.0, f64::max);
        if loudest <= 0.0 {
            continue;
        }
        looks += 1;
        let floor = loudest * 10f64.powf(SOUNDS_DB / 20.0);
        missing += usize::from(levels[0] < floor);
    }
    looks >= LEAST_LOOKS && missing as f64 >= CHORD_SHARE * looks as f64
}
