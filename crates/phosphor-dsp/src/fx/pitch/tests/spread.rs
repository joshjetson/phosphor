//! The searches spread over the samples before a splice, driven hard:
//! odd blocks, the pitch gliding through no shift and back, the mode
//! changed in the middle of searches, at 48 and 192 kHz. The debug build
//! checks that no search ever spends more in a sample than it is allowed;
//! what is held here is that nothing breaks and the sound stays bounded.

use super::*;

/// Blocks of awkward lengths, round and round.
const BLOCKS: [usize; 6] = [1, 7, 129, 333, 64, 1_000];

fn torture(rate: f64, mode: f32) {
    let mut p = shifter(rate, &[(PARAM_MODE, mode), (PARAM_GLIDE, 80.0), (PARAM_DETUNE, 15.0)]);
    let n = rate as usize * 3;
    let x: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / rate;
            let hit = if (i as f64 / rate * 4.0).fract() < 0.004 { 0.8 } else { 0.0 };
            (0.3 * (TAU * 41.2 * t).sin() + 0.2 * (TAU * 330.0 * t).sin() + hit) as f32
        })
        .collect();
    let (mut at, mut turn, mut loudest) = (0usize, 0usize, 0.0f32);
    while at < n {
        let len = BLOCKS[turn % BLOCKS.len()].min(n - at);
        // Every so often the pitch is sent somewhere new — through no
        // shift, so a sweep turns round mid-search — and now and then the
        // mode changes under the searches.
        if turn % 9 == 0 {
            p.set_param_natural(PARAM_SEMI, [7.0, -5.0, 12.0, -12.0, 0.5, -0.5][turn / 9 % 6]);
        }
        if turn % 41 == 40 {
            p.set_param_natural(PARAM_MODE, if p.param_natural(PARAM_MODE) == 0.0 { 1.0 } else { 0.0 });
        }
        let (mut l, mut r) = (x[at..at + len].to_vec(), x[at..at + len].to_vec());
        p.process(&mut l, &mut r);
        loudest = l.iter().chain(&r).fold(loudest, |a, v| if v.is_finite() { a.max(v.abs()) } else { f32::INFINITY });
        at += len;
        turn += 1;
    }
    assert!(loudest < 2.0, "mode {mode} at {rate}: the loudest sample was {loudest}");
}

#[test]
fn tape_searches_hold_up_under_any_blocks_glides_and_changes() {
    for rate in [48_000.0, 192_000.0] {
        torture(rate, 0.0);
    }
}

#[test]
fn harmonizer_searches_hold_up_under_any_blocks_glides_and_changes() {
    for rate in [48_000.0, 192_000.0] {
        torture(rate, 1.0);
    }
}
