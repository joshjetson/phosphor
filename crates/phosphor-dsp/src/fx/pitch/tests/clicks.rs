//! Test 7: nothing clicks — a pitch thrown between its ends, the bypass
//! thrown both ways, the input cut and brought back.
//!
//! A click is a step the waveform around it does not take, so each is
//! measured as the largest sample-to-sample step, against the largest the
//! steady signal takes on its own.

use super::*;

fn steps(y: &[f32]) -> f32 {
    y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// **The pitch thrown an octave either way and back, at the quickest
/// glide**: the largest step while it moves stays within 6 dB of the
/// largest an octave-up tone takes standing still.
pub(super) fn a_square_on_the_pitch_does_not_click(mode: f32) {
    let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_GLIDE, GLIDE_FLOOR_MS)]);
    let late = p.latency();
    let x = sine(440.0, 0.5, FS as usize * 3, FS);
    let quarter = FS as usize / 4;
    let mut y = Vec::new();
    for (i, chunk) in x.chunks(quarter).enumerate() {
        p.set_param_natural(PARAM_SEMI, if i % 2 == 0 { 12.0 } else { -12.0 });
        y.extend(mono(&mut p, chunk, 128));
    }
    let moving = steps(&y[late + quarter..]);
    let still = steps(&sine(880.0, 0.5, 4_800, FS));
    println!("mode {mode}: worst step thrown {moving:.4}, an octave up standing {still:.4}");
    assert!(moving <= 2.0 * still, "mode {mode}: the pitch throw stepped {moving:.4} against {still:.4}");
}

#[test]
fn tape_takes_a_square_on_the_pitch() {
    a_square_on_the_pitch_does_not_click(0.0);
}

/// **The bypass thrown both ways while shifted**: the dry it fades to is
/// the input at the same delay, so the fade is a level change between two
/// signals in time — no comb, no step — and once it lands what comes out is
/// that dry exactly.
pub(super) fn the_bypass_lands_on_the_delayed_dry(mode: f32) {
    let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, 5.0)]);
    let late = p.latency();
    let x = sine(330.0, 0.5, FS as usize * 2, FS);
    let half = FS as usize / 2;
    let mut y = mono(&mut p, &x[..half], 128);
    p.set_bypassed(true);
    y.extend(mono(&mut p, &x[half..2 * half], 128));
    p.set_bypassed(false);
    y.extend(mono(&mut p, &x[2 * half..], 128));
    let worst = steps(&y[late..]);
    let still = steps(&sine(330.0 * (5.0f64 / 12.0).exp2(), 0.5, 4_800, FS));
    println!("mode {mode}: worst step through the bypass {worst:.4}, the shifted tone's {still:.4}");
    assert!(worst <= 1.5 * still, "mode {mode}: the bypass stepped {worst:.4} against {still:.4}");
    // Landed: the delayed input, sample for sample, through the same 2×
    // pair the wet takes.
    let landed = &y[half + FS as usize / 10..2 * half];
    let expected = &x[half + FS as usize / 10 - late..2 * half - late];
    let error = landed.iter().zip(expected).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(error < 0.01, "mode {mode}: bypassed, the output is {error} away from the delayed input");
}

#[test]
fn tape_bypass_lands_on_the_delayed_dry() {
    the_bypass_lands_on_the_delayed_dry(0.0);
}

/// **A change of mode crosses over**: through every pair of modes, on a
/// tone, the largest step while the modes cross is no larger than the
/// tone's own — the two engines' outputs are faded, never cut, even though
/// they run at different delays.
#[test]
fn a_change_of_mode_does_not_click() {
    let still = steps(&sine(330.0 * (5.0f64 / 12.0).exp2(), 0.5, 4_800, FS));
    for from in 0..Mode::ALL.len() {
        for to in (0..Mode::ALL.len()).filter(|&to| to != from) {
            let mut p = shifter(FS, &[(PARAM_MODE, from as f32), (PARAM_SEMI, 5.0)]);
            let x = sine(330.0, 0.5, FS as usize * 2, FS);
            let settle = p.latency().max(mode_latency(Mode::ALL[to], FS)) + FS as usize / 4;
            let mut y = mono(&mut p, &x[..settle], 128);
            p.set_param_natural(PARAM_MODE, to as f32);
            y.extend(mono(&mut p, &x[settle..], 128));
            let worst = steps(&y[settle - FS as usize / 10..]);
            println!("{:?} to {:?}: worst step {worst:.4} against the tone's {still:.4}", Mode::ALL[from], Mode::ALL[to]);
            assert!(worst <= 1.5 * still, "{:?} to {:?} stepped {worst:.4}", Mode::ALL[from], Mode::ALL[to]);
        }
    }
}

/// The input cut to silence and brought back, both at a zero crossing so
/// the input itself does not click: neither does the output. (A 240 Hz
/// tone crosses zero every hundred samples at 48 kHz.)
pub(super) fn a_cut_and_a_return_do_not_click(mode: f32) {
    let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, -7.0)]);
    let mut x = sine(240.0, 0.5, FS as usize * 2, FS);
    x[FS as usize / 2..FS as usize].iter_mut().for_each(|v| *v = 0.0);
    let y = mono(&mut p, &x, 128);
    let still = steps(&sine(240.0, 0.5, 4_800, FS));
    let output = steps(&y[p.latency()..]);
    println!("mode {mode}: cut and return step {output:.4}, the tone's own {still:.4}");
    assert!(output <= still * 1.25, "mode {mode}: the cut stepped {output:.4} against the tone's {still:.4}");
}

#[test]
fn a_cut_and_a_return_through_tape_do_not_click() {
    a_cut_and_a_return_do_not_click(0.0);
}
