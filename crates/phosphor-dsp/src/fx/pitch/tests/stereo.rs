//! Test 5: the stereo image holds. Both sides share every join, so a mono
//! input stays mono to the bit, and a time difference between the sides
//! comes out as a tape would give it — scaled by the speed, since the
//! whole grain is played faster or slower — with the sides still alike.

use super::*;

/// A chord with some movement in it, the same on both sides.
fn chord(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            (0.15 * ((TAU * 196.0 * t).sin() + (TAU * 246.94 * t).sin() + (TAU * 293.66 * t).sin() + (TAU * 1_174.7 * t).sin() * (TAU * 3.0 * t).cos()))
                as f32
        })
        .collect()
}

/// **A mono input stays mono**: to the bit (`within` zero), or no further
/// apart than `within`. The splice engines share every read between the
/// sides; the spectral stretcher works each side on its own, and its sides
/// part by rounding, under 0.0003 of full scale.
pub(super) fn mono_stays_mono(mode: f32, within: f32) {
    let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, -5.0), (PARAM_CENTS, 20.0)]);
    let x = chord(FS as usize);
    let (l, r) = run(&mut p, &x, &x, 256);
    let worst = l.iter().zip(&r).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    println!("mode {mode}: the sides part by {worst:e} at most");
    assert!(worst <= within, "mode {mode}: the sides parted by {worst:e}");
}

#[test]
fn tape_keeps_mono_mono() {
    mono_stays_mono(0.0, 0.0);
}

/// The lag of `b` behind `a` in samples, to a fraction, by the peak of
/// their cross-correlation, and the normalised correlation there.
fn lag(a: &[f32], b: &[f32], most: i64) -> (f64, f64) {
    let at = |d: i64| -> f64 {
        let n = a.len() as i64;
        (most..n - most).map(|i| f64::from(a[i as usize]) * f64::from(b[(i + d) as usize])).sum()
    };
    let best = (-most..=most).max_by(|&x, &y| at(x).total_cmp(&at(y))).unwrap();
    let (before, peak, after) = (at(best - 1), at(best), at(best + 1));
    let offset = 0.5 * (before - after) / (before - 2.0 * peak + after);
    let energy = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>();
    (best as f64 + offset, peak / (energy(a) * energy(b)).sqrt())
}

/// **A time difference between the sides is kept, scaled by the speed**:
/// the right 0.3 ms behind the left comes out 0.3 ms over the ratio behind
/// it, within 0.05 ms, and the two sides stay alike.
pub(super) fn the_sides_keep_their_time(mode: f32) {
    let itd = 14usize;
    for semi in [-7.0f32, 5.0] {
        let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, semi)]);
        let x = chord(FS as usize * 2);
        let right: Vec<f32> = std::iter::repeat_n(0.0, itd).chain(x.iter().copied()).take(x.len()).collect();
        let (l, r) = run(&mut p, &x, &right, 256);
        let settled = p.latency() + FS as usize / 4;
        let (got, alike) = lag(&l[settled..], &r[settled..], 40);
        let want = itd as f64 / (f64::from(semi) / 12.0).exp2();
        println!("mode {mode} {semi:+} st: the right lags {got:.2} samples (a tape: {want:.2}), correlation {alike:.3}");
        assert!((got - want).abs() * 1000.0 / FS <= 0.05, "mode {mode} {semi:+}: the right lags {got:.2}, not {want:.2}");
        assert!(alike >= 0.95, "mode {mode} {semi:+}: the sides came apart, correlation {alike:.3}");
    }
}

#[test]
fn tape_keeps_the_sides_in_time() {
    the_sides_keep_their_time(0.0);
}
