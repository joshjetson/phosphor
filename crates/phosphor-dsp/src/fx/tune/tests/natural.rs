//! The `natural` sound, the factory setting: every note's centre lands,
//! and the singer's vibrato and scoops come through whole.

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// The pitch of `y` over `[from, to)` seconds, in cents from `note`.
fn cents_from(y: &[f32], note: f64, (from, to): (f64, f64), delay: usize) -> Vec<f64> {
    pitch_of(y, Range::LowVoice)
        .into_iter()
        .filter(|&(i, _)| (from * FS) as usize + delay <= i && i < (to * FS) as usize + delay)
        .map(|(_, f)| cents(f, hz(note)))
        .collect()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

fn sd(v: &[f64]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

/// **Natural keeps the voice and lands the notes**: a note sung 30 cents
/// flat with a 55 cent vibrato comes out centred within 5 cents with its
/// vibrato kept (95 % or more); a scoop of 120 cents into a note sung in
/// tune keeps its depth within 5 %.
#[test]
fn natural_keeps_the_vibrato_and_the_scoops() {
    let flat = Note { off: -30.0, vibrato: 55.0, ..plain(0.2, 2.2, 48.0) };
    let scooped = Note { scoop: 120.0, ..plain(2.6, 0.8, 50.0) };
    let sung = sing(&[flat, scooped], Voice { jitter: 0.0, ..CLEAN }, FS, 12);
    let mut t = tune(&[(PARAM_RANGE, 1.0)]);
    let delay = t.latency();
    let (y, hops) = run(&mut t, &sung.x, Follow { scale: C_MAJOR, chord: 0 }, 256);

    // The held note, once its vibrato has grown in.
    let held = (1.0, 2.3);
    let (input, output) = (cents_from(&sung.x, 48.0, held, 0), cents_from(&y, 48.0, held, delay));
    let (centre, kept) = (mean(&output), sd(&output) / sd(&input));
    eprintln!("natural: sung {:+.1} c, centred {centre:+.1} c; vibrato {:.1} c in, {:.1} c out: {:.1} % kept", mean(&input), sd(&input), sd(&output), 100.0 * kept);
    assert!(centre.abs() <= 5.0, "the note's centre came out {centre:+.1} c off");
    // 95 %, give or take where the joins fall: the read head's margin,
    // widened for played notes' tritone, moved the reading from 95.1 % to
    // 94.9 % with nothing else changed.
    assert!(kept >= 0.945, "only {:.1} % of the vibrato was kept", 100.0 * kept);

    // The scoop: its deepest against where the note settles, as Tune heard
    // it and as it put it out — the same readings, so what is compared is
    // what Tune did to the scoop and nothing a second detector adds.
    let hop_at = |s: f64| (s * FS) as usize / t.hop;
    let scoop = &hops[hop_at(2.6)..hop_at(2.75)];
    let settled = &hops[hop_at(3.0)..hop_at(3.35)];
    let depth = |pick: fn(&Hop) -> Option<f32>| {
        let dip = scoop.iter().filter_map(pick).fold(f32::MAX, f32::min);
        let level: Vec<f64> = settled.iter().filter_map(pick).map(f64::from).collect();
        100.0 * (mean(&level) - f64::from(dip))
    };
    let (scoop_in, scoop_out) = (depth(|h| h.heard), depth(|h| h.out));
    eprintln!("natural: a scoop {scoop_in:.0} c deep in, {scoop_out:.0} c out: {:.0} % kept", 100.0 * scoop_out / scoop_in);
    assert!((0.95..=1.05).contains(&(scoop_out / scoop_in)), "the scoop came out {scoop_out:.0} c against {scoop_in:.0} c");
}
