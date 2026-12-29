//! The tools that move notes in time or reshape them: legato, chop,
//! glue, reverse, strum, duplicate and overlaps.
//!
//! A tool that sets a note's start or end by rule makes that the note's
//! played timing too — there is nothing earlier for quantize to go back
//! to.

use phosphor_core::clip::{NoteSnapshot, Played};
use phosphor_core::note_pressure::NotePressure;

use super::{drop_doubles, follow, retain, MIN_LEN};

/// Each note at `picked` held until the next of them starts — a chord's
/// notes all to the next chord — lengthening or trimming it. The last
/// keeps its length. Returns how many changed.
pub fn legato(notes: &mut [NoteSnapshot], picked: &[usize]) -> usize {
    let mut starts: Vec<i64> = picked.iter().filter_map(|&i| notes.get(i).map(|n| n.start_tick)).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut changed = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let Some(&next) = starts.iter().find(|&&s| s > n.start_tick) else { continue };
        let length = next - n.start_tick;
        if length != n.duration_ticks {
            n.duration_ticks = length;
            n.played.end = 0;
            changed += 1;
        }
    }
    changed
}

/// `n` cut at `at`, strictly inside it: the front, and the rest from
/// `at`, its pressure kept where it was in time.
fn cut(n: &NoteSnapshot, at: i64) -> (NoteSnapshot, NoteSnapshot) {
    let mut front = NoteSnapshot { played: Played::NONE, ..n.clone() };
    front.duration_ticks = at - n.start_tick;
    let mut back = front.clone();
    back.duration_ticks = n.duration_ticks;
    back.trim_front(at);
    (front, back)
}

/// Every note at `picked` cut at every line of a grid `step` ticks apart
/// that falls inside it. Returns the pieces' places.
pub fn chop(notes: &mut Vec<NoteSnapshot>, picked: &[usize], step: i64) -> Vec<usize> {
    let step = step.max(1);
    let mut out = Vec::with_capacity(notes.len());
    let mut pieces = Vec::new();
    for (i, n) in std::mem::take(notes).into_iter().enumerate() {
        if !picked.contains(&i) {
            out.push(n);
            continue;
        }
        let mut rest = n;
        let mut line = (rest.start_tick.div_euclid(step) + 1) * step;
        while line < rest.end_tick() {
            let (front, back) = cut(&rest, line);
            pieces.push(out.len());
            out.push(front);
            rest = back;
            line += step;
        }
        pieces.push(out.len());
        out.push(rest);
    }
    *notes = out;
    pieces
}

/// The note at `i` cut in two at `at`, when `at` is strictly inside it.
/// Returns the two halves' places.
pub fn chop_at(notes: &mut Vec<NoteSnapshot>, i: usize, at: i64) -> Option<(usize, usize)> {
    let n = notes.get(i)?;
    if at <= n.start_tick || at >= n.end_tick() {
        return None;
    }
    let (front, back) = cut(n, at);
    notes[i] = front;
    notes.insert(i + 1, back);
    Some((i, i + 1))
}

/// The notes at `picked` of one key that touch or overlap, joined into
/// one: from the first's start to the last's end, at the first's
/// velocity, each one's pressure kept where it was in time. Returns the
/// joined notes' places.
pub fn glue(notes: &mut Vec<NoteSnapshot>, picked: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = picked.iter().copied().filter(|&i| i < notes.len()).collect();
    order.sort_by_key(|&i| (notes[i].note, notes[i].start_tick));
    let mut keep = vec![true; notes.len()];
    let mut run: Option<usize> = None;
    for &i in &order {
        match run {
            Some(r) if notes[r].note == notes[i].note && notes[i].start_tick <= notes[r].end_tick() => {
                let next = notes[i].clone();
                let first = &mut notes[r];
                let mut points = first.pressure.points().to_vec();
                points.extend(next.pressure.shifted(next.start_tick - first.start_tick).points());
                first.pressure = NotePressure::from_points(points);
                first.duration_ticks = first.duration_ticks.max(next.end_tick() - first.start_tick);
                first.played = Played::NONE;
                keep[i] = false;
            }
            _ => run = Some(i),
        }
    }
    let map = retain(notes, &keep);
    follow(picked, &map)
}

/// The notes at `picked` played backwards across `span`: a note ending
/// at the span's end starts at its start. Returns how many moved.
pub fn reverse(notes: &mut [NoteSnapshot], picked: &[usize], span: (i64, i64)) -> usize {
    let mut moved = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let start = (span.0 + span.1 - n.end_tick()).max(0);
        moved += usize::from(start != n.start_tick);
        n.start_tick = start;
        n.played = Played::NONE;
    }
    moved
}

/// The chords among the notes at `picked` — notes starting within a 32nd
/// of each other — rolled: each note `per_note` ticks after the one
/// below it (above it, when not `up`), its end where it was. Returns how
/// many chords were rolled.
pub fn strum(notes: &mut [NoteSnapshot], picked: &[usize], per_note: i64, up: bool) -> usize {
    let together = phosphor_core::transport::Transport::PPQ / 8;
    let mut order: Vec<usize> = picked.iter().copied().filter(|&i| i < notes.len()).collect();
    order.sort_by_key(|&i| notes[i].start_tick);
    let mut chords = 0;
    let mut at = 0;
    while at < order.len() {
        let base = notes[order[at]].start_tick;
        let mut chord: Vec<usize> = order[at..].iter().copied().take_while(|&i| notes[i].start_tick - base < together).collect();
        at += chord.len();
        if chord.len() < 2 {
            continue;
        }
        chord.sort_by_key(|&i| notes[i].note);
        if !up {
            chord.reverse();
        }
        for (k, &i) in chord.iter().enumerate() {
            let n = &mut notes[i];
            let start = (base + k as i64 * per_note).min(n.end_tick() - MIN_LEN.min(n.duration_ticks));
            n.trim_front(start);
        }
        chords += 1;
    }
    chords
}

/// The notes at `picked` copied `by` ticks later — right after the span
/// they were picked from. A copy starting at or past `room` is not made,
/// one reaching past it ends there; a copy landing on a note of its key
/// on its tick is one note, the harder. Returns the copies' places.
pub fn duplicate(notes: &mut Vec<NoteSnapshot>, picked: &[usize], by: i64, room: i64) -> Vec<usize> {
    let first_copy = notes.len();
    let copies: Vec<NoteSnapshot> = picked
        .iter()
        .filter_map(|&i| notes.get(i))
        .filter(|n| n.start_tick + by < room)
        .map(|n| {
            let mut c = NoteSnapshot { start_tick: n.start_tick + by, ..n.clone() };
            c.duration_ticks = c.duration_ticks.min(room - c.start_tick);
            c
        })
        .collect();
    let made: Vec<usize> = (first_copy..first_copy + copies.len()).collect();
    notes.extend(copies);
    let map = drop_doubles(notes);
    follow(&made, &map)
}

/// Overlaps among the notes at `picked` cut away: a note ends where the
/// next of its key starts — or, `mono`, where the next of any key starts,
/// a chord's top note the one that stays. Returns how many changed and
/// the notes' places after.
pub fn overlaps(notes: &mut Vec<NoteSnapshot>, picked: &[usize], mono: bool) -> (usize, Vec<usize>) {
    let mut keep = vec![true; notes.len()];
    let mut order: Vec<usize> = picked.iter().copied().filter(|&i| i < notes.len()).collect();
    let voice = |n: &NoteSnapshot| if mono { 0 } else { u16::from(n.note) + 1 };
    order.sort_by_key(|&i| (voice(&notes[i]), notes[i].start_tick, std::cmp::Reverse(notes[i].note), std::cmp::Reverse(notes[i].velocity)));
    let mut changed = 0;
    // Struck together, the first in the order — the top note, or on one
    // key the harder — is the line; the rest are under it all the way.
    for pair in order.windows(2) {
        let (a, b) = (&notes[pair[0]], &notes[pair[1]]);
        if voice(a) == voice(b) && a.start_tick == b.start_tick {
            keep[pair[1]] = false;
            changed += 1;
        }
    }
    order.retain(|&i| keep[i]);
    for pair in order.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if voice(&notes[a]) == voice(&notes[b]) && notes[a].end_tick() > notes[b].start_tick {
            notes[a].duration_ticks = notes[b].start_tick - notes[a].start_tick;
            notes[a].played.end = 0;
            changed += 1;
        }
    }
    let map = retain(notes, &keep);
    (changed, follow(picked, &map))
}
