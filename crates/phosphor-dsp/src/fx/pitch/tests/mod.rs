//! The pitch shifter measured: each file one concern, each test one of the
//! plan's numbered measurements.

use std::f64::consts::TAU;

use super::*;

mod accuracy;
mod artefacts;
mod clean;
mod clicks;
mod cpu;
mod formants;
mod harmonizer;
mod latency;
mod low;
mod meter;
mod priming;
mod render;
mod sounds;
mod spread;
mod stereo;

/// The session rate most tests run at.
const FS: f64 = 48_000.0;

/// A shifter at `rate` with `settings` written and snapped, as a session
/// load leaves one.
fn shifter(rate: f64, settings: &[(usize, f32)]) -> PitchShifter {
    let mut p = PitchShifter::new(rate);
    for &(index, value) in settings {
        p.set_param_natural(index, value);
    }
    p.snap();
    p
}

/// Run a stereo signal through in blocks of `block`, answering both sides.
fn run(p: &mut PitchShifter, left: &[f32], right: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (left.to_vec(), right.to_vec());
    for (lc, rc) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        p.process(lc, rc);
    }
    (l, r)
}

/// A mono signal run through both sides, the left answered.
fn mono(p: &mut PitchShifter, x: &[f32], block: usize) -> Vec<f32> {
    run(p, x, x, block).0
}

fn sine(hz: f64, amplitude: f64, frames: usize, fs: f64) -> Vec<f32> {
    (0..frames).map(|i| (amplitude * (TAU * hz * i as f64 / fs).sin()) as f32).collect()
}
