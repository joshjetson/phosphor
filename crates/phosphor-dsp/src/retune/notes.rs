//! A voice's pitch cut into the notes it sang.
//!
//! A sung note is not a steady pitch: it scoops in from below, wavers with
//! a vibrato of half a semitone or more, drifts, and glides into the next.
//! What tells one note from the next is not how fast the pitch moves — a
//! vibrato moves faster than most glides — but where it *settles*: the
//! mean over a sixth of a second either side of a moment, which a 5–6 Hz
//! vibrato all but cancels in, jumps by a semitone where a new note
//! begins. So:
//!
//! 1. the voiced stretches, a short unvoiced gap bridged where the pitch
//!    carries straight on across it (a voice through a consonant);
//! 2. in each, a cut wherever the settled pitch either side of a moment
//!    differs by more than [`CHANGE_ST`], at the moment it differs most;
//! 3. neighbours — touching, or a moment apart ([`NEAR_S`]) — that settle
//!    within [`SAME_ST`] of each other joined, and a piece too short to be
//!    a note ([`SHORTEST_S`]) — a scoop, a voice's first cycles, the tail
//!    of a glide — given to the neighbour it is nearer in pitch.
//!
//! A note's **centre** is the median pitch of its body: past its first
//! fifth (a scoop lives there) and short of its last tenth (a glide away),
//! where a vibrato's median is the pitch it is sung round.

use crate::pitch::offline::Contour;

/// A note found in a recording.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detected {
    /// Its first frame and one past its last.
    pub start: u64,
    pub end: u64,
    /// The pitch it is sung round, as a MIDI number with cents.
    pub centre: f64,
}

/// An unvoiced gap this short, the pitch carrying on within this across
/// it, is bridged.
const BRIDGE_S: f64 = 0.025;
const BRIDGE_ST: f64 = 0.75;
/// The settled pitch is the mean over this either side of a moment, and
/// needs at least `SIDE_S` of voice on each side to be judged.
const WINDOW_S: f64 = 0.16;
const SIDE_S: f64 = 0.05;
/// A new note: the settled pitch either side differs by this.
const CHANGE_ST: f64 = 0.6;
/// Shorter than this is a piece of a note, not a note.
const SHORTEST_S: f64 = 0.07;
/// Neighbours settling this near are one note.
const SAME_ST: f64 = 0.5;
/// A voiced stretch on its own this short is a click or a breath: dropped.
const LONE_S: f64 = 0.04;
/// Pieces this near each other, seconds, are neighbours: a voice's first
/// cycles heard a moment before its note settles belong to the note.
const NEAR_S: f64 = 0.05;

/// Hertz as a MIDI number.
#[must_use]
pub fn midi_of(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// A piece of a voiced stretch, in hops: `[a, b)`, and the pitch it is
/// sung round.
#[derive(Debug, Clone, Copy)]
struct Piece {
    a: usize,
    b: usize,
    centre: f64,
}

/// The pitch at every hop of `hz` as a MIDI number, `None` where unvoiced.
fn pitches(hz: &[f32]) -> Vec<Option<f64>> {
    hz.iter().map(|&hz| (hz > 0.0).then(|| midi_of(f64::from(hz)))).collect()
}

/// The voiced stretches, `[a, b)` in hops, short gaps bridged.
fn stretches(m: &[Option<f64>], bridge: usize) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut k = 0;
    while k < m.len() {
        if m[k].is_none() {
            k += 1;
            continue;
        }
        let a = k;
        while k < m.len() && m[k].is_some() {
            k += 1;
        }
        let carried = runs.last().filter(|&&(_, b)| a - b <= bridge).is_some_and(|&(_, b)| {
            let (before, after) = (m[b - 1].unwrap_or(0.0), m[a].unwrap_or(0.0));
            (before - after).abs() < BRIDGE_ST
        });
        match runs.last_mut() {
            Some(last) if carried => last.1 = k,
            _ => runs.push((a, k)),
        }
    }
    runs
}

/// The median pitch of `[a, b)`'s body.
fn centre(m: &[Option<f64>], a: usize, b: usize, hops_per_s: f64) -> f64 {
    let len = b - a;
    let head = (len / 5).max((0.04 * hops_per_s) as usize).min(len / 2);
    let tail = len / 10;
    let mut body: Vec<f64> = m[a + head..b - tail].iter().flatten().copied().collect();
    if body.is_empty() {
        body = m[a..b].iter().flatten().copied().collect();
    }
    body.sort_by(f64::total_cmp);
    body.get(body.len() / 2).copied().unwrap_or(0.0)
}

/// Where a voiced stretch `[a, b)` changes note, in hops.
fn cuts(m: &[Option<f64>], (a, b): (usize, usize), hops_per_s: f64) -> Vec<usize> {
    let window = (WINDOW_S * hops_per_s) as usize;
    let side = (SIDE_S * hops_per_s) as usize;
    let shortest = (SHORTEST_S * hops_per_s) as usize;
    // Running sums of the voiced pitches and of how many there are.
    let mut sum = vec![0.0; b - a + 1];
    let mut count = vec![0usize; b - a + 1];
    for (i, v) in m[a..b].iter().enumerate() {
        sum[i + 1] = sum[i] + v.unwrap_or(0.0);
        count[i + 1] = count[i] + usize::from(v.is_some());
    }
    let mean = |from: usize, to: usize| {
        let n = count[to] - count[from];
        (n >= side).then(|| (sum[to] - sum[from]) / n as f64)
    };
    let change: Vec<f64> = (0..=b - a)
        .map(|i| match (mean(i.saturating_sub(window), i), mean(i, (i + window).min(b - a))) {
            (Some(before), Some(after)) => (after - before).abs(),
            _ => 0.0,
        })
        .collect();
    let mut found: Vec<usize> = (1..b - a).filter(|&i| change[i] > CHANGE_ST).collect();
    // The strongest first, each keeping a note's length clear of it.
    found.sort_by(|&x, &y| change[y].total_cmp(&change[x]));
    let mut kept: Vec<usize> = Vec::new();
    for i in found {
        if kept.iter().all(|&k| k.abs_diff(i) >= shortest) {
            kept.push(i);
        }
    }
    kept.sort_unstable();
    kept.into_iter().map(|i| a + i).collect()
}

/// Join neighbours that are one note, and give pieces too short to be a
/// note to the nearer neighbour; drop what stands alone and is shorter
/// still.
fn tidy(mut pieces: Vec<Piece>, m: &[Option<f64>], hops_per_s: f64) -> Vec<Piece> {
    let shortest = (SHORTEST_S * hops_per_s) as usize;
    let lone = (LONE_S * hops_per_s) as usize;
    let gap = (NEAR_S * hops_per_s) as usize;
    loop {
        let touching = |p: &Piece, q: &Piece| q.a - p.b <= gap;
        let same = (1..pieces.len()).find(|&i| touching(&pieces[i - 1], &pieces[i]) && (pieces[i - 1].centre - pieces[i].centre).abs() < SAME_ST);
        let short = || (0..pieces.len()).filter(|&i| pieces[i].b - pieces[i].a < shortest).min_by_key(|&i| pieces[i].b - pieces[i].a);
        let (into, from) = if let Some(i) = same {
            (i - 1, i)
        } else if let Some(i) = short() {
            let before = i.checked_sub(1).filter(|&j| touching(&pieces[j], &pieces[i]));
            let after = Some(i + 1).filter(|&j| j < pieces.len() && touching(&pieces[i], &pieces[j]));
            let gap = |j: Option<usize>| j.map_or(f64::INFINITY, |j: usize| (pieces[j].centre - pieces[i].centre).abs());
            match (before, after) {
                (None, None) => {
                    if pieces[i].b - pieces[i].a < lone {
                        pieces.remove(i);
                        continue;
                    }
                    // A short note on its own is still a note.
                    break;
                }
                _ if gap(before) <= gap(after) => (i - 1, i),
                _ => (i, i + 1),
            }
        } else {
            break;
        };
        let (a, b) = (pieces[into].a, pieces[from].b);
        pieces[into] = Piece { a, b, centre: centre(m, a, b, hops_per_s) };
        pieces.remove(from);
    }
    pieces
}

/// The pitch frames `[start, end)` of a take are sung round, by a note's
/// own rule — what a note cut in two or two joined are centred on. `None`
/// where none of it is voiced.
#[must_use]
pub fn centre_between(c: &Contour, start: u64, end: u64) -> Option<f64> {
    let (a, b) = ((start as usize / c.hop).min(c.hz.len()), (end as usize).div_ceil(c.hop).min(c.hz.len()));
    let m = pitches(&c.hz[a..b.max(a)]);
    m.iter().any(Option::is_some).then(|| centre(&m, 0, m.len(), c.rate / c.hop as f64))
}

/// The notes of a recording's contour, in order.
#[must_use]
pub(crate) fn notes(c: &Contour) -> Vec<Detected> {
    let hops_per_s = c.rate / c.hop as f64;
    let m = pitches(&c.hz);
    let mut pieces = Vec::new();
    for run in stretches(&m, (BRIDGE_S * hops_per_s).ceil() as usize) {
        let mut from = run.0;
        for cut in cuts(&m, run, hops_per_s).into_iter().chain([run.1]) {
            pieces.push(Piece { a: from, b: cut, centre: centre(&m, from, cut, hops_per_s) });
            from = cut;
        }
    }
    let frames = |hop: usize| (hop * c.hop) as u64;
    tidy(pieces, &m, hops_per_s).into_iter().map(|p| Detected { start: frames(p.a), end: frames(p.b), centre: p.centre }).collect()
}
