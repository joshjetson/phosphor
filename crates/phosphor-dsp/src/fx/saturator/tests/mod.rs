//! The saturator measured: each file one concern.

use std::f64::consts::TAU;

use super::matching::MATCH_PEAK;
use super::*;

mod alias;
mod cost;
mod latency;
mod level;
mod sounds;

const FS: f64 = 48_000.0;

/// A saturator at 48 kHz with `settings` written and snapped.
fn saturator(settings: &[(usize, f32)]) -> Saturator {
    let mut s = Saturator::new(FS);
    for &(index, value) in settings {
        s.set_param_natural(index, value);
    }
    s.snap();
    s
}

/// `input` through `s` in blocks of `block`, both channels the same;
/// answers the left channel.
fn render(s: &mut Saturator, input: &[f32], block: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len());
    for chunk in input.chunks(block) {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        s.process(&mut l, &mut r);
        out.extend_from_slice(&l);
    }
    out
}

fn sine(hz: f64, amplitude: f64, n: usize) -> Vec<f32> {
    (0..n).map(|i| (amplitude * (TAU * hz * i as f64 / FS).sin()) as f32).collect()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1.0e-300).log10()
}

fn mode_index(mode: Mode) -> f32 {
    Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32
}
