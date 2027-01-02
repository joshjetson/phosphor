//! The hard-tune sound, exactly: a glide becomes a staircase through the
//! scale's notes, the vibrato is taken out, and a note sung between two
//! flips between them only when warble asks for it.

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// The notes a run of hops corrected to, in order, each once.
fn steps(hops: &[Hop]) -> Vec<i32> {
    let mut notes: Vec<i32> = Vec::new();
    for hop in hops {
        if let Some(out) = hop.out {
            let n = out.round() as i32;
            if notes.last() != Some(&n) {
                notes.push(n);
            }
        }
    }
    notes
}

/// **A glide becomes a staircase**: C4 to G4 over 400 ms lands on every
/// semitone in turn chromatically — seven steps — and on the scale's notes
/// in C major — four.
#[test]
fn a_glide_becomes_a_staircase_through_the_scale() {
    let glide = [plain(0.2, 0.4, 60.0), Note { glide: 0.4, ..plain(0.6, 0.8, 67.0) }];
    let sung = sing(&glide, Voice { jitter: 0.0, ..CLEAN }, FS, 2);
    for (name, mask, want) in [("chromatic", CHROMATIC, vec![60, 61, 62, 63, 64, 65, 66, 67]), ("C major", C_MAJOR, vec![60, 62, 64, 65, 67])] {
        let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_WARBLE, 1.0)]);
        let (_, hops) = run(&mut t, &sung.x, Follow { scale: mask, chord: 0 }, 128);
        // From the first note's middle to the second's, clear of both
        // ends' onsets and releases.
        let got = steps(&hops[(0.4 * FS) as usize / t.hop..(1.2 * FS) as usize / t.hop]);
        eprintln!("{name}: {} steps, {got:?}", got.len().saturating_sub(1));
        assert_eq!(got, want, "{name}");
    }
}

/// How many times the note corrected to changed over a run of hops.
fn flips(hops: &[Hop]) -> usize {
    steps(hops).len().saturating_sub(1)
}

/// A note sung 45 cents sharp of C4 with a ±60 cent vibrato for 1.7 s: the
/// vibrato crosses the midpoint to C♯ and back at every swing.
fn sharp_vibrato() -> Vec<f32> {
    let note = Note { off: 45.0, vibrato: 60.0, ..plain(0.2, 2.0, 60.0) };
    sing(&[note], Voice { jitter: 0.0, ..CLEAN }, FS, 6).x
}

/// **The warble is chosen, not suffered.** From the raw pitch, with no
/// margin, the note flips between C and C♯ at every swing of the vibrato —
/// the robot's warble. From the vibrato's centre, it holds one note.
#[test]
fn the_warble_comes_only_when_asked_for() {
    let x = sharp_vibrato();
    let count = |warble: f32| {
        let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_WARBLE, warble)]);
        let (_, hops) = run(&mut t, &x, Follow { scale: CHROMATIC, chord: 0 }, 256);
        // Past the vibrato's growing in, clear of the release.
        flips(&hops[(0.7 * FS) as usize / t.hop..(2.1 * FS) as usize / t.hop])
    };
    let (warbling, steady) = (count(1.0), count(0.0));
    eprintln!("a sharp note under a wide vibrato: {warbling} flips with warble, {steady} without");
    assert!(warbling >= 10, "warble flipped only {warbling} times");
    assert!(steady <= 1, "without warble it flipped {steady} times");
}

/// The spread of a run of pitches about its own mean, cents.
fn spread(pitches: &[f64]) -> f64 {
    let cents: Vec<f64> = pitches.iter().map(|&p| 1200.0 * p.log2()).collect();
    let mean = cents.iter().sum::<f64>() / cents.len() as f64;
    (cents.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / cents.len() as f64).sqrt()
}

/// **Speed 0 takes the vibrato out** with no look-ahead: what is left of a
/// 55 cent vibrato is at most 15 % of it, on a man's voice and a woman's.
#[test]
fn speed_nought_takes_the_vibrato_out() {
    for (base, range, formants) in [(48.0, 1.0f32, 1.0), (64.0, 0.0, 1.2)] {
        let note = Note { vibrato: 55.0, ..plain(0.2, 2.5, base) };
        let sung = sing(&[note], Voice { formants, jitter: 0.0, ..CLEAN }, FS, 8);
        let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_RANGE, range)]);
        let delay = t.latency();
        let (y, _) = run(&mut t, &sung.x, Follow { scale: CHROMATIC, chord: 0 }, 256);
        let rng = Range::ALL[range as usize];
        let (from, to) = ((1.0 * FS) as usize, (2.5 * FS) as usize);
        let input: Vec<f64> = pitch_of(&sung.x, rng).into_iter().filter(|(i, _)| (from..to).contains(i)).map(|(_, f)| f).collect();
        let output: Vec<f64> = pitch_of(&y, rng).into_iter().filter(|(i, _)| (from + delay..to + delay).contains(i)).map(|(_, f)| f).collect();
        let left = spread(&output) / spread(&input);
        eprintln!("base {base}: vibrato {:.1} c in, {:.1} c out: {:.0} % left", spread(&input), spread(&output), 100.0 * left);
        assert!(left <= 0.15, "base {base}: {:.0} % of the vibrato left", 100.0 * left);
    }
}
