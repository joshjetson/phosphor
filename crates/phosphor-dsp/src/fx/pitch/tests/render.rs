//! Test 10: render = playback. The same input and the same moves give the
//! same output to the bit, whatever blocks the host cuts it into: every
//! schedule — the grains, the joins, the glide, the spectral engine's
//! chunks — counts samples from the effect's own start, never blocks.

use super::*;

/// The moves: at each frame, the controls set there.
type Moves = [(usize, &'static [(usize, f32)])];

/// Run `input` through a fresh shifter in blocks of `block`, setting each
/// move's controls exactly at its frame — a block boundary in every run, so
/// only the engine's own schedule can differ between them.
fn render(mode: f32, input: &[f32], moves: &Moves, block: usize) -> Vec<f32> {
    let mut p = shifter(FS, &[(PARAM_MODE, mode)]);
    let mut out = Vec::with_capacity(input.len());
    let mut from = 0;
    let mut cuts: Vec<(usize, &[(usize, f32)])> = moves.to_vec();
    cuts.push((input.len(), &[]));
    for (until, settings) in cuts {
        let (l, r) = run(&mut p, &input[from..until], &input[from..until], block);
        out.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
        for &(index, value) in settings {
            p.set_param_natural(index, value);
        }
        from = until;
    }
    out
}

/// Every block size gives the same bits as one sample at a time, with the
/// pitch moving — a glide up, a jump down, a glide back — through a chord.
pub(super) fn blocks_agree(mode: f32, extra: &'static [(usize, f32)]) {
    let frames = FS as usize * 2;
    let input: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            (0.2 * ((TAU * 220.0 * t).sin() + (TAU * 277.18 * t).sin() + (TAU * 329.63 * t).sin())) as f32
        })
        .collect();
    let moves: &Moves = &[
        (0, extra),
        (9_000, &[(PARAM_SEMI, 7.0), (PARAM_GLIDE, 200.0)]),
        (40_000, &[(PARAM_SEMI, -5.0), (PARAM_GLIDE, 15.0), (PARAM_CENTS, 30.0)]),
        (70_011, &[(PARAM_SEMI, 0.0), (PARAM_CENTS, 0.0), (PARAM_GLIDE, 400.0)]),
    ];
    let reference = render(mode, &input, moves, 1);
    assert!(reference.iter().any(|v| v.abs() > 0.05), "the render is silent");
    for block in [37, 64, 128, 1024, 4096] {
        let other = render(mode, &input, moves, block);
        let first = reference.iter().zip(&other).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first, None, "mode {mode}: blocks of {block} part from blocks of one at sample {first:?}");
    }
}

#[test]
fn tape_renders_the_same_in_any_blocks() {
    blocks_agree(0.0, &[]);
}
