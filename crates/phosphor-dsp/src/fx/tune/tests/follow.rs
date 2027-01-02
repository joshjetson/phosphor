//! Following the notes it is handed: a chord change retargets at its
//! sample, a chord's tones pull from further off, and the strip's bypass
//! and remove do what the studio units' do.

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// C major's chord and F major's, as the song hands them over.
const C_CHORD: Follow = Follow { scale: C_MAJOR, chord: 1 | 1 << 4 | 1 << 7 };
const F_CHORD: Follow = Follow { scale: 0b0110_1011_0101, chord: 1 << 5 | 1 << 9 | 1 };

/// The reading halfway through a note: past its onset, clear of the
/// release, where the voice is steady.
fn middle(hops: &[Hop]) -> (f32, f32) {
    let voiced: Vec<(f32, f32)> = hops.iter().filter_map(|h| Some((h.heard?, h.out?))).collect();
    voiced[voiced.len() / 2]
}

/// A voice held 48 cents above E4, between E and F.
fn between_e_and_f(seconds: f64) -> Vec<f32> {
    sing(&[Note { off: 48.0, ..plain(0.1, seconds, 64.0) }], Voice { jitter: 0.0, ..CLEAN }, FS, 3).x
}

/// **A chord change retargets at its sample.** Under C the voice between
/// E and F lands on E, a chord tone; the block is split where F comes in,
/// and the first hop after it lands on F, F's chord tone — nothing
/// decided before the change hears it.
#[test]
fn a_chord_change_retargets_where_it_lands() {
    let x = between_e_and_f(1.2);
    let mut t = tune(&HARD);
    let change = (0.8 * FS) as usize + 37;
    let (mut l, mut r) = (x.clone(), x.clone());
    let mut before = Vec::new();
    let mut after = Vec::new();
    t.process(&mut l[..change], &mut r[..change], C_CHORD, &mut |hop| before.push(hop));
    t.process(&mut l[change..], &mut r[change..], F_CHORD, &mut |hop| after.push(hop));
    let last = before.last().and_then(|h| h.out).expect("voiced before the change");
    let first = after.first().and_then(|h| h.out).expect("voiced after the change");
    eprintln!("under C: {last:.2}; the first hop under F, {} samples later: {first:.2}", t.hop - change % t.hop);
    assert_eq!(last.round(), 64.0, "under C the voice should land on E");
    assert_eq!(first.round(), 65.0, "the first hop under F should land on F");
}

/// **Chord tones pull from further off**: 52 cents above E, nearer F, the
/// voice lands on F in the plain scale but on E when E is a tone of the
/// chord — a chord tone captures out to 60 cents, a passing note to 40.
#[test]
fn a_chord_tone_pulls_from_further_off() {
    let x = sing(&[Note { off: 52.0, ..plain(0.1, 0.6, 64.0) }], Voice { jitter: 0.0, ..CLEAN }, FS, 3).x;
    let landed = |follow: Follow| {
        let mut t = tune(&HARD);
        let (_, hops) = run(&mut t, &x, follow, 128);
        Some(middle(&hops).1.round())
    };
    assert_eq!(landed(Follow { scale: C_MAJOR, chord: 0 }), Some(65.0), "no chord: the nearest wins, F");
    assert_eq!(landed(C_CHORD), Some(64.0), "E is C's chord tone and pulls from 52 cents");
}

/// **Bypass and remove, as the studio units have them**: with E bypassed
/// a voice 30 cents above it is left where it is; with E removed it goes
/// to the next nearest note, F.
#[test]
fn the_strip_bypasses_and_removes() {
    let x = sing(&[Note { off: 30.0, ..plain(0.1, 0.6, 64.0) }], Voice { jitter: 0.0, ..CLEAN }, FS, 3).x;
    let landed = |rule: f32| {
        let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_NOTE_C + 4, rule)]);
        let (_, hops) = run(&mut t, &x, Follow { scale: C_MAJOR, chord: 0 }, 128);
        middle(&hops)
    };
    let (_, out) = landed(0.0);
    assert!((out - 64.0).abs() < 0.02, "followed, E: {out}");
    let (heard_free, out_free) = landed(2.0);
    assert!((out_free - heard_free).abs() < 0.02, "bypassed, the voice is left alone: {heard_free} -> {out_free}");
    let (_, out_removed) = landed(3.0);
    assert!((out_removed - 65.0).abs() < 0.02, "removed, the next nearest is F: {out_removed}");
}
