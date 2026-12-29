//! The gate measured: its timing to the sample, no chatter, no clicks,
//! the key, the lookahead and the bypass.

use super::*;

mod behaviour;
mod timing;

const FS: f64 = 48_000.0;

fn gate(settings: &[(usize, f32)]) -> Gate {
    let mut g = Gate::new(FS);
    for &(index, value) in settings {
        g.set_param_natural(index, value);
    }
    g.snap();
    g
}

/// `input` through `g` in blocks of `block`, both channels the same, keyed
/// by `key` when there is one; answers the left channel.
fn render(g: &mut Gate, input: &[f32], block: usize, key: Option<&[f32]>) -> Vec<f32> {
    let mut out = Vec::with_capacity(input.len());
    for (b, chunk) in input.chunks(block).enumerate() {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        let keyed = key.map(|k| &k[b * block..b * block + chunk.len()]);
        g.process(&mut l, &mut r, keyed.map(|k| (k, k)));
        out.extend_from_slice(&l);
    }
    out
}

fn ms(n: f64) -> usize {
    (n * FS / 1000.0).round() as usize
}

fn sine(hz: f64, amplitude: f64, n: usize) -> Vec<f32> {
    (0..n).map(|i| (amplitude * (std::f64::consts::TAU * hz * i as f64 / FS).sin()) as f32).collect()
}
