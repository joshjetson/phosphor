//! The path through a recording's candidates: one period, or silence, a
//! hop, chosen so the whole run costs least.
//!
//! What a hop costs is how poorly its chosen period matches — its dip — or,
//! for silence, a flat price; what a step between hops costs is how far
//! the pitch jumps. A voice moves little from one 2.67 ms hop to the next,
//! even through a vibrato (a ±70 c vibrato at 6 Hz moves 7 c a hop), so an
//! octave jump for a hop or two is dearer than the slightly better match
//! that tempted it: the cure for YIN's octave errors that the live tracker
//! gets from preferring its last pitch, here with the whole recording
//! either side. A note sung after a jump is reached through a hop of
//! silence or by paying for the jump once.
//!
//! The Viterbi algorithm: for every hop and state, the cheapest way to be
//! there, and where it came from; then back from the cheapest end.

use super::offline::{Candidate, Heard};

/// A hop's match: this much for a dip of 1.
const MATCH: f64 = 10.0;
/// A loud hop said to be silent.
const SILENT: f64 = 2.5;
/// Going from silence to a voice or back.
const SWITCH: f64 = 3.0;
/// A jump between hops: `(semitones / JUMP)²`, no more than `MOST_JUMP`.
const JUMP: f64 = 0.4;
const MOST_JUMP: f64 = 30.0;

/// A step from a period to another, both coarse samples.
fn jump(from: f64, to: f64) -> f64 {
    let semitones = 12.0 * (from / to).log2();
    (semitones / JUMP).powi(2).min(MOST_JUMP)
}

/// Each hop's choice: the index of its candidate, or `None` for silence.
pub(crate) fn choose(heard: &Heard) -> Vec<Option<usize>> {
    let hops = heard.hops.len();
    // State 0 is silence; state i + 1 is candidate i.
    let mut back: Vec<Vec<u8>> = Vec::with_capacity(hops);
    let mut was: Vec<f64> = vec![0.0];
    let mut prev: &[Candidate] = &[];
    for k in 0..hops {
        let here = &heard.hops[k];
        let mut now = vec![f64::INFINITY; here.len() + 1];
        let mut from = vec![0u8; here.len() + 1];
        let silent = if heard.loud[k] { SILENT } else { 0.0 };
        // Into silence: from silence, or from any voice.
        for (j, &w) in was.iter().enumerate() {
            let c = w + if j == 0 { 0.0 } else { SWITCH };
            if c < now[0] {
                (now[0], from[0]) = (c, j as u8);
            }
        }
        now[0] += silent;
        for (i, &cand) in here.iter().enumerate() {
            let mut best = (was[0] + SWITCH, 0u8);
            for (j, p) in prev.iter().enumerate() {
                let c = was[j + 1] + jump(p.period, cand.period);
                if c < best.0 {
                    best = (c, (j + 1) as u8);
                }
            }
            (now[i + 1], from[i + 1]) = (best.0 + MATCH * cand.dip, best.1);
        }
        back.push(from);
        was = now;
        prev = here;
    }
    let mut state = was.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i);
    let mut chosen = vec![None; hops];
    for k in (0..hops).rev() {
        chosen[k] = state.checked_sub(1);
        state = usize::from(back[k][state]);
    }
    chosen
}
