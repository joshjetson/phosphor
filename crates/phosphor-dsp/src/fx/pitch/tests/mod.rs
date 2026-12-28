//! The pitch shifter measured: each file one concern, each test one of the
//! plan's numbered measurements.

use super::*;

mod latency;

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

/// Where a click lands: the first sample past half its peak.
fn onset(y: &[f32]) -> Option<usize> {
    let top = y.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    (top > 0.0).then(|| y.iter().position(|v| v.abs() >= 0.5 * top)).flatten()
}
