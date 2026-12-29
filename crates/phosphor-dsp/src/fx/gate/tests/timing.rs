//! The gate's times, to the sample: it opens in its attack, holds for its
//! hold past its window, closes over its release, and with a lookahead it
//! is open before the sound arrives.

use super::*;

/// A steady level of 0.5 from `on` until `off`, a whisper (−80 dBFS)
/// around it: what a gate sees of a note.
fn note(n: usize, on: usize, off: usize) -> Vec<f32> {
    (0..n).map(|i| if (on..off).contains(&i) { 0.5 } else { 1.0e-4 }).collect()
}

/// The gain the gate applied at each sample, from a steady input.
fn gains(out: &[f32], input: &[f32]) -> Vec<f64> {
    out.iter().zip(input).map(|(&o, &i)| f64::from(o) / f64::from(i)).collect()
}

/// **It opens in exactly its attack**: from the first sample over the
/// threshold to fully open in 0.5 ms (24 samples), a straight line.
#[test]
fn it_opens_in_its_attack() {
    let input = note(ms(200.0), ms(50.0), ms(150.0));
    let out = render(&mut gate(&[]), &input, 64, None);
    let g = gains(&out, &input);
    let on = ms(50.0);
    let open = (on..on + ms(5.0)).find(|&i| g[i] >= 1.0).expect("it opened") - on;
    println!("opened in {open} samples (the attack is {})", ms(0.5));
    assert!(open.abs_diff(ms(0.5)) <= 1, "opened in {open} samples");
    assert!(g[on + ms(0.25)] > 0.45 && g[on + ms(0.25)] < 0.55, "half way it is at {}", g[on + ms(0.25)]);
}

/// **It holds, then closes over exactly its release**: the gain stays
/// whole for the detector's window and the hold after the note ends, then
/// falls the whole 80 dB in 100 ms — in a straight line of decibels — and
/// is exact silence after.
#[test]
fn it_holds_then_closes_over_its_release() {
    let input = note(ms(400.0), ms(50.0), ms(150.0));
    let out = render(&mut gate(&[]), &input, 64, None);
    let g = gains(&out, &input);
    let off = ms(150.0);
    let falling = (off..input.len()).find(|&i| g[i] < 1.0).expect("it closed") - off;
    let expected = ms(1000.0 * detector::WINDOW_SECONDS) + ms(20.0);
    println!("held {falling} samples after the note (window and hold: {expected})");
    assert!(falling.abs_diff(expected) <= 2, "held {falling} samples");
    let start = off + falling;
    let shut = (start..input.len()).find(|&i| g[i] == 0.0).expect("it shut") - start;
    println!("closed in {shut} samples (the release is {})", ms(100.0));
    assert!(shut.abs_diff(ms(100.0)) <= 2, "closed in {shut} samples");
    let half = 20.0 * g[start + ms(50.0)].log10();
    assert!((half + 40.0).abs() < 0.5, "half way through the release it is {half:.2} dB, not -40");
}

/// **With a lookahead it is open before the sound arrives**: 5 ms ahead
/// with a 2 ms attack, the note comes out delayed by exactly 5 ms and
/// whole from its first sample.
#[test]
fn a_lookahead_opens_it_before_the_sound() {
    let ahead = LOOKAHEADS_MS.iter().position(|&m| m == 5.0).unwrap() as f32;
    let mut g = gate(&[(PARAM_LOOKAHEAD, ahead), (PARAM_ATTACK, 2.0)]);
    assert_eq!(g.latency(), ms(5.0));
    let input = note(ms(200.0), ms(50.0), ms(150.0));
    let out = render(&mut g, &input, 64, None);
    let arrives = ms(55.0);
    assert!(out[arrives - 1].abs() < 1.0e-3, "something came out before the note");
    for (i, &v) in out.iter().enumerate().skip(arrives).take(ms(10.0)) {
        assert_eq!(v, 0.5, "the note's front was cut at {i}");
    }
}

/// **Flipped it ducks**: a loud key takes the track down by its range,
/// exactly, and lets it back up when the key goes.
#[test]
fn flipped_it_ducks_by_its_range() {
    let n = ms(600.0);
    let track = vec![0.25f32; n];
    let key = note(n, ms(100.0), ms(300.0));
    let out = render(&mut gate(&[(PARAM_FLIP, 1.0), (PARAM_RANGE, -12.0), (PARAM_THRESHOLD, -30.0)]), &track, 64, Some(&key));
    let ducked = 20.0 * (f64::from(out[ms(250.0)]) / 0.25).log10();
    let before = out[ms(90.0)];
    let after = out[n - 1];
    println!("ducked {ducked:.3} dB under the key");
    assert!((ducked + 12.0).abs() < 0.01, "ducked {ducked} dB");
    assert_eq!((before, after), (0.25, 0.25), "the duck did not let go");
}
