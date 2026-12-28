//! Listening in: matched loudness and the delta, and that neither touches
//! the sound unless asked.

use super::*;
use crate::meter::LoudnessMeter;

fn loudness(left: &[f32], right: &[f32]) -> f64 {
    let mut meter = LoudnessMeter::new(FS as u32);
    let interleaved: Vec<f32> = left.iter().zip(right).flat_map(|(a, b)| [*a, *b]).collect();
    meter.feed(&interleaved);
    meter.integrated().unwrap_or(f64::NEG_INFINITY)
}

fn listening(monitor: u8, x: &[f32]) -> Vec<f32> {
    let mut lim = limiter(FS, 0, -1.0);
    lim.set_param_natural(PARAM_GAIN, 12.0);
    lim.snap();
    lim.set_monitor(monitor);
    mono_run(&mut lim, x)
}

/// **Matched is the limiter at the input's loudness.** A drum loop pushed
/// 12 dB into the limiter comes out several decibels louder; matched, its
/// last six seconds are within half a loudness unit of what went in.
#[test]
fn matched_is_heard_at_the_inputs_loudness() {
    let x: Vec<f32> = drum_loop(10.0, FS).iter().map(|v| v * 0.5).collect();
    let tail = 4 * FS as usize;
    let input = loudness(&x[tail..], &x[tail..]);
    let plain = listening(LISTEN_OFF, &x);
    let matched = listening(LISTEN_MATCHED, &x);
    let (loud, heard) = (loudness(&plain[tail..], &plain[tail..]), loudness(&matched[tail..], &matched[tail..]));
    println!("input {input:.2} LUFS, limited {loud:.2}, matched {heard:.2}");
    assert!(loud > input + 3.0, "the limiter did not make it louder");
    assert!((heard - input).abs() < 0.5, "matched is {:.2} LU off the input", heard - input);
}

/// **Watching changes nothing.** With the panel open (the loudness being
/// measured) and nothing asked for, the output is the output, to the bit.
#[test]
fn watching_changes_nothing() {
    let x: Vec<f32> = drum_loop(3.0, FS).iter().map(|v| v * 0.5).collect();
    assert_eq!(listening(LISTEN_WATCHED, &x), listening(LISTEN_OFF, &x));
}

/// **The delta is exactly what is taken away, at the input's level**: with
/// the output brought back down by the drive, the two add up to the input
/// held back by the latency, to a rounding — so switching to it is never
/// louder than what went in.
#[test]
fn the_delta_is_what_is_taken_away() {
    let x = noise((0.5 * FS) as usize, 0.75, 4);
    let out = listening(LISTEN_OFF, &x);
    let delta = listening(LISTEN_DELTA, &x);
    let drive = crate::meter::level_of(12.0);
    let worst = out.iter().zip(&delta).zip(&x).map(|((o, d), v)| f64::from((o / drive + d - v).abs())).fold(0.0, f64::max);
    assert!(worst < 1e-5, "delta and output come to {worst:e} away from the input");
    let loudest = delta.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(loudest <= 0.75 + 1e-4, "the delta came out at {loudest}, louder than the input");
}
