//! Clean primed while the song plays: a change into clean, or the bypass
//! lifted in clean, waits while the stretcher takes in the input's history
//! a few chunks at a time, then sounds exactly as a shifter in clean all
//! along would.

use super::*;

/// Dark noise, the same every run: under a few hundred hertz, where the
/// 2× filters are a plain delay, so a shifter at no shift is the input in
/// time and anything else it does shows.
fn dark(frames: usize) -> Vec<f32> {
    let (mut state, mut a, mut b) = (0x1234_5678_u32, 0.0f32, 0.0f32);
    (0..frames)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (state >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
            a += 0.04 * (white - a);
            b += 0.04 * (a - b);
            b * 4.0
        })
        .collect()
}

/// How far `y` strays from `x` held back `late`, over each 20 ms from
/// `from` to the end: the worst, in decibels against the signal.
fn worst_stray(y: &[f32], x: &[f32], late: usize, from: usize) -> f64 {
    (from..y.len() - 960)
        .step_by(960)
        .map(|w| {
            let stray: f64 = (w..w + 960).map(|i| f64::from(y[i] - x[i - late]).powi(2)).sum();
            let signal: f64 = (w..w + 960).map(|i| f64::from(x[i - late]).powi(2)).sum();
            10.0 * (stray / signal).log10()
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// **A change into clean sounds as clean**: tape until a second in, then
/// clean. Until clean has primed the output is tape's, and once across it
/// is the input held back clean's delay to within −35 dB — the first frame
/// across as much as a second later.
#[test]
fn a_change_into_clean_primes_then_sounds_as_clean() {
    let x = dark(FS as usize * 2);
    let mut p = shifter(FS, &[(PARAM_MODE, 0.0)]);
    let at = FS as usize;
    let mut y = mono(&mut p, &x[..at], 128);
    p.set_param_natural(PARAM_MODE, 2.0);
    y.extend(mono(&mut p, &x[at..], 128));
    let primed = at + prime_frames(FS);
    let tape = worst_stray(&y[..primed], &x, mode_latency(Mode::Tape, FS), at - 9_600);
    let clean = worst_stray(&y, &x, mode_latency(Mode::Clean, FS), primed + 128 + 960);
    println!("priming, tape strays {tape:.1} dB; across, clean strays {clean:.1} dB");
    assert!(tape <= -35.0, "tape went astray while clean primed: {tape:.1} dB");
    assert!(clean <= -35.0, "clean, once across, strays {clean:.1} dB");
}

/// **Lifting the bypass in clean**: bypassed, the dry is heard at clean's
/// delay; lifted, the dry goes on while clean primes, then the shifter
/// fades in — at no shift never straying from the input in time.
#[test]
fn lifting_the_bypass_in_clean_primes_while_the_dry_plays() {
    let x = dark(FS as usize * 2);
    let mut p = shifter(FS, &[(PARAM_MODE, 2.0)]);
    p.set_bypassed(true);
    let at = FS as usize;
    let mut y = mono(&mut p, &x[..at], 128);
    p.set_bypassed(false);
    y.extend(mono(&mut p, &x[at..], 128));
    let stray = worst_stray(&y, &x, mode_latency(Mode::Clean, FS), at - 9_600);
    println!("lifting the bypass in clean, the most it strays is {stray:.1} dB");
    assert!(stray <= -35.0, "lifting the bypass strayed {stray:.1} dB");
}
