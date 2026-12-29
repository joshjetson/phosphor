//! The filter measured: each file one concern.

use std::f64::consts::TAU;

use phosphor_plugin::TransportInfo;

use super::*;

mod cost;
mod modulation;
mod pitch;
mod response;
mod sounds;

const FS: f64 = 48_000.0;

/// A filter at 48 kHz with `settings` written and snapped, as a session
/// load leaves one.
fn filter(settings: &[(usize, f32)]) -> Filter {
    let mut f = Filter::new(FS);
    for &(index, value) in settings {
        f.set_param_natural(index, value);
    }
    f.snap();
    f
}

/// `input` through `f` in blocks of `block`, both channels the same,
/// stopped; answers the left channel.
fn render(f: &mut Filter, input: &[f32], block: usize) -> Vec<f32> {
    render_at(f, input, block, |_| TransportInfo::default(), None)
}

/// The same with the song's position for each block's first frame and an
/// optional key.
fn render_at(f: &mut Filter, input: &[f32], block: usize, song: impl Fn(usize) -> TransportInfo, key: Option<&[f32]>) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len());
    for (b, chunk) in input.chunks(block).enumerate() {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        let start = b * block;
        let keyed = key.map(|k| &k[start..start + chunk.len()]);
        f.process(&mut l, &mut r, &song(start), keyed.map(|k| (k, k)));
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

/// The song playing at `bpm` from the top, at frame `at`.
fn playing(bpm: f64, at: usize) -> TransportInfo {
    let seconds = at as f64 / FS;
    TransportInfo { playing: true, seconds, beats: seconds * bpm / 60.0, tempo_bpm: bpm, ..TransportInfo::default() }
}

fn type_index(kind: Kind) -> f32 {
    TYPES.iter().position(|&k| k == kind).unwrap() as f32
}
