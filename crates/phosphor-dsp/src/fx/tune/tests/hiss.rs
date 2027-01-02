//! Consonants pass as they came: an s, an sh, an f and a breath between
//! two notes sung flat leave the voice unshifted, while both notes on
//! either side are still corrected.

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// Where the noise sits between the two notes, seconds.
const GAP: (f64, f64) = (0.75, 0.95);
/// How long a consonant takes to rise out of the note's tail before it
/// is told, seconds: each fades in over a tenth of a second, and the sh,
/// the duskiest, is told 18 ms in.
const RISE: f64 = 0.020;

/// Plain noise for the sounds the singer does not make: a small
/// generator, so each sound is the same every run.
fn noise(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed | 1;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// Two notes 40 cents flat around the gap, the second with a fricative
/// before it when `s`; `colour` shapes one sample of white noise into the
/// consonant put in the gap, or `None` for none.
fn two_notes(s: bool, mut colour: Option<impl FnMut(f64) -> f64>) -> Vec<f32> {
    let first = Note { off: -40.0, ..plain(0.2, GAP.0 - 0.2, 60.0) };
    let second = if s {
        Note { off: -40.0, fricative: GAP.1 - GAP.0, ..plain(GAP.0, 0.6 + GAP.1 - GAP.0, 64.0) }
    } else {
        Note { off: -40.0, ..plain(GAP.1, 0.6, 64.0) }
    };
    let mut x = sing(&[first, second], Voice { jitter: 0.0, ..CLEAN }, FS, 8).x;
    if let Some(colour) = colour.as_mut() {
        let mut white = noise(5);
        let (a, b) = ((GAP.0 * FS) as usize, (GAP.1 * FS) as usize);
        for (i, v) in x.iter_mut().enumerate().take(b).skip(a) {
            let fade = (std::f64::consts::PI * (i - a) as f64 / (b - a) as f64).sin();
            *v += (0.08 * fade * colour(white())) as f32;
        }
    }
    x
}

/// The shift after every block of one hop: (sample, semitones).
fn shifts(x: &[f32]) -> Vec<(usize, f64)> {
    let mut t = tune(&HARD);
    let (mut l, mut r) = (x.to_vec(), x.to_vec());
    let mut out = Vec::new();
    let hop = t.hop;
    for (i, (lc, rc)) in l.chunks_mut(hop).zip(r.chunks_mut(hop)).enumerate() {
        t.process(lc, rc, Follow { scale: CHROMATIC, chord: 0 }, &mut |_| {});
        out.push(((i + 1) * hop, t.shift));
    }
    out
}

/// White noise shaped into a consonant, a sample at a time.
type Colour = Box<dyn FnMut(f64) -> f64>;

/// A resonator's sample through `f0` hertz, a second-order band-pass.
fn band(f0: f64, q: f64) -> impl FnMut(f64) -> f64 {
    let w = std::f64::consts::TAU * f0 / FS;
    let r = 1.0 - w / (2.0 * q);
    let (mut y1, mut y2) = (0.0, 0.0);
    move |x| {
        let y = (1.0 - r) * x + 2.0 * r * w.cos() * y1 - r * r * y2;
        (y2, y1) = (y1, y);
        y * 4.0
    }
}

/// A one-pole low-pass at `fc` hertz: a breath, its energy low but its
/// hiss reaching high.
fn soft(fc: f64) -> impl FnMut(f64) -> f64 {
    let a = 1.0 - (-std::f64::consts::TAU * fc / FS).exp();
    let mut y = 0.0;
    move |x| {
        y += a * (x - y);
        y * 2.0
    }
}

/// **A consonant is left alone**: through an s, an sh, an f and a breath
/// the shift is exactly nought from 20 ms in to the consonant's end,
/// where without the check it would still be letting the last note's
/// correction go; each note on either side is still corrected.
#[test]
fn consonants_pass_through_unshifted() {
    let cases: [(&str, bool, Option<Colour>); 4] = [
        ("s", true, None),
        ("sh", false, Some(Box::new(band(3_000.0, 1.5)))),
        ("f", false, Some(Box::new(|x| x))),
        ("breath", false, Some(Box::new(soft(4_000.0)))),
    ];
    for (name, s, colour) in cases {
        let x = two_notes(s, colour);
        let got = shifts(&x);
        let over = |(from, to): (f64, f64)| got.iter().filter(move |&&(i, _)| (from * FS) as usize <= i && i < (to * FS) as usize).map(|&(_, s)| s);
        let gap = (GAP.0 + RISE, GAP.1);
        let stray = over(gap).fold(0.0f64, |m, s| m.max(s.abs()));
        let before = over((0.4, GAP.0 - 0.05)).sum::<f64>() / over((0.4, GAP.0 - 0.05)).count() as f64;
        let after = over((GAP.1 + 0.2, GAP.1 + 0.5)).sum::<f64>() / over((GAP.1 + 0.2, GAP.1 + 0.5)).count() as f64;
        eprintln!("{name}: shift before {before:+.2} st, through it at most {stray:.4}, after {after:+.2}");
        assert_eq!(stray, 0.0, "{name}: shifted by {stray} semitones");
        assert!((before - 0.4).abs() < 0.1 && (after - 0.4).abs() < 0.1, "{name}: the notes were not corrected ({before}, {after})");
    }
}

/// Without a consonant, the gap is plain silence after the first note, and
/// its correction lets go over a breath's release instead — the check above
/// tells the consonant by its sound, not by the gap.
#[test]
fn a_silent_gap_lets_go_as_before() {
    let got = shifts(&two_notes(false, None::<fn(f64) -> f64>));
    // 40 ms after the voice stops, the release is still under way.
    let at = ((GAP.0 + 0.04) * FS) as usize;
    let early = got.iter().find(|&&(i, _)| i >= at).map_or(0.0, |&(_, s)| s);
    eprintln!("silence: {early:+.3} st 40 ms after the note");
    assert!(early > 0.0, "a silent gap let go at once");
}
