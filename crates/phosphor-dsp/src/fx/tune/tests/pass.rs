//! Passing: with played notes asked for and none held, the voice comes out
//! exactly as it went in, at the same delay — and the next note held
//! corrects it again from the voice as sung.

use super::*;
use crate::sung::{sing, Voice, CLEAN};

/// **Passing is the dry to the bit**: once the crossing is over, what
/// comes out is what went in `latency` samples before, every sample,
/// while a voice sung flat goes by; told to correct again, it lands the
/// note.
#[test]
fn passing_is_the_dry_to_the_bit_and_correcting_comes_back() {
    let note = Note { off: -40.0, ..plain(0.1, 1.8, 60.0) };
    let x = sing(&[note], Voice { jitter: 0.0, ..CLEAN }, FS, 3).x;
    let mut t = tune(&HARD);
    t.set_aim(Aim::Pass);
    t.snap();
    let late = t.latency();
    let (mut l, mut r) = (x.clone(), x.clone());
    let half = (1.0 * FS) as usize;
    let follow = Follow { scale: CHROMATIC, chord: 0 };
    for (lc, rc) in l[..half].chunks_mut(256).zip(r[..half].chunks_mut(256)) {
        t.process(lc, rc, follow, &mut |_| {});
    }
    let differ = (late..half).filter(|&i| l[i] != x[i - late]).count();
    assert_eq!(differ, 0, "{differ} samples passed differ from the input {late} samples before");
    assert_eq!(t.shift, 0.0, "passing lets the correction go, so the next note starts from the voice as sung");
    t.set_aim(Aim::Song);
    let mut shifts = Vec::new();
    for (lc, rc) in l[half..].chunks_mut(128).zip(r[half..].chunks_mut(128)) {
        t.process(lc, rc, follow, &mut |_| {});
        shifts.push(t.shift);
    }
    let settled = shifts[shifts.len() / 2];
    eprintln!("passing: 0 of {} samples differ; correcting again, the shift is {settled:+.2} st", half - late);
    assert!((settled - 0.4).abs() < 0.1, "correcting again the flat note lands: {settled}");
}
