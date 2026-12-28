//! Clean primed while the song plays: a change into clean, or the bypass
//! lifted in clean, waits while the stretcher takes in the input's history
//! a few chunks at a time, then sounds exactly as a shifter in clean all
//! along would.

use super::super::spectral::WHOLE_STARTS;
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

/// A second of `x` through a fresh shifter in tape, then the rest after a
/// change into clean, in blocks of `block`, `between` run on the shifter
/// before each block after the change with how many have gone.
fn into_clean(x: &[f32], block: usize, mut between: impl FnMut(&mut PitchShifter, usize)) -> Vec<f32> {
    let mut p = shifter(FS, &[(PARAM_MODE, 0.0)]);
    let at = FS as usize;
    let mut y = mono(&mut p, &x[..at], block);
    p.set_param_natural(PARAM_MODE, 2.0);
    for (n, chunk) in x[at..].chunks(block).enumerate() {
        between(&mut p, n);
        y.extend(mono(&mut p, chunk, block));
    }
    y
}

/// **Frame for frame, whatever the steps**: a change into clean run in the
/// 32-frame steps an LFO runs a chain in, and in blocks of 1 000, comes out
/// the very same samples — the wait counted frame by frame, the crossing
/// starting on the frame it runs out, as the mixer's lines do.
#[test]
fn a_change_into_clean_is_the_same_in_any_steps() {
    let x = dark(FS as usize * 2);
    let starts = WHOLE_STARTS.with(std::cell::Cell::get);
    let (small, large) = (into_clean(&x, 32, |_, _| {}), into_clean(&x, 1_000, |_, _| {}));
    assert!(small == large, "the change into clean differs between steps of 32 and blocks of 1 000");
    assert_eq!(WHOLE_STARTS.with(std::cell::Cell::get), starts, "clean started all at once");
}

/// **A panic mid-wait**: the tails cut a tenth of the way through clean's
/// priming, the change carries on from the silence and crosses on time —
/// in step with the mixer's lines, which keep their wait through a panic —
/// and once across, clean is the input since the panic, held back.
#[test]
fn a_panic_while_clean_primes_keeps_the_change_on_time() {
    let x = dark(FS as usize * 2);
    let starts = WHOLE_STARTS.with(std::cell::Cell::get);
    let y = into_clean(&x, 128, |p, n| {
        if n == 4 {
            p.reset();
        }
    });
    let at = FS as usize;
    let cut = at + 4 * 128;
    let heard: Vec<f32> = x.iter().enumerate().map(|(i, &v)| if i < cut { 0.0 } else { v }).collect();
    let clean = worst_stray(&y, &heard, mode_latency(Mode::Clean, FS), at + prime_frames(FS) + 960 + mode_latency(Mode::Clean, FS));
    println!("after a panic mid-wait, clean strays {clean:.1} dB");
    assert!(clean <= -35.0, "after a panic mid-wait clean strays {clean:.1} dB");
    assert_eq!(WHOLE_STARTS.with(std::cell::Cell::get), starts, "clean started all at once");
}

/// **Lifting the bypass in clean**: bypassed, the dry is heard at clean's
/// delay; lifted, the dry goes on while clean primes, then the shifter
/// fades in — at no shift never straying from the input in time.
#[test]
fn lifting_the_bypass_in_clean_primes_while_the_dry_plays() {
    let x = dark(FS as usize * 2);
    let starts = WHOLE_STARTS.with(std::cell::Cell::get);
    let mut p = shifter(FS, &[(PARAM_MODE, 2.0)]);
    p.set_bypassed(true);
    let at = FS as usize;
    let mut y = mono(&mut p, &x[..at], 128);
    p.set_bypassed(false);
    y.extend(mono(&mut p, &x[at..], 128));
    let stray = worst_stray(&y, &x, mode_latency(Mode::Clean, FS), at - 9_600);
    println!("lifting the bypass in clean, the most it strays is {stray:.1} dB");
    assert!(stray <= -35.0, "lifting the bypass strayed {stray:.1} dB");
    assert_eq!(WHOLE_STARTS.with(std::cell::Cell::get), starts, "clean started all at once");
}
