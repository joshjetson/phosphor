//! The tools about how hard and how exactly notes are played — velocity,
//! humanize — and "select by", which narrows a target to some of it.

use phosphor_core::clip::{NoteSnapshot, Played};

/// Every note at `picked` set to `set` (or left as it is) and then scaled
/// by `scale` percent, kept to 1-127. Returns how many changed.
pub fn velocity(notes: &mut [NoteSnapshot], picked: &[usize], set: Option<u8>, scale: u16) -> usize {
    let mut changed = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let base = u32::from(set.unwrap_or(n.velocity));
        let to = ((base * u32::from(scale) + 50) / 100).clamp(1, 127) as u8;
        changed += usize::from(to != n.velocity);
        n.velocity = to;
    }
    changed
}

/// A humanize: how far a note may land from where it is, either way, in
/// ticks, and how much its velocity may change, either way — drawn from
/// `seed`, so one draw scaled is the same push at any amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Humanize {
    pub timing: i64,
    pub velocity: u8,
    pub seed: u64,
}

/// A draw in -1000..=1000 from `state`, xorshift: the same seed, the same
/// draws, so a humanize heard in the preview is the one that is kept.
fn draw(state: &mut u64) -> i64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % 2001) as i64 - 1000
}

/// The notes at `picked` nudged off the grid and their velocities varied,
/// as a player's hands would — each note moved whole, inside the clip's
/// `len`. Where each lands is then where it was played. Returns how many
/// changed.
pub fn humanize(notes: &mut [NoteSnapshot], picked: &[usize], h: Humanize, len: i64) -> usize {
    let mut state = h.seed | 1;
    let mut changed = 0;
    for &i in picked {
        let (dt, dv) = (draw(&mut state), draw(&mut state));
        let Some(n) = notes.get_mut(i) else { continue };
        let start = (n.start_tick + h.timing * dt / 1000).clamp(0, (len - n.duration_ticks).max(0));
        let vel = (i64::from(n.velocity) + i64::from(h.velocity) * dv / 1000).clamp(1, 127) as u8;
        changed += usize::from(start != n.start_tick || vel != n.velocity);
        n.start_tick = start;
        n.velocity = vel;
        n.played = Played::NONE;
    }
    changed
}

/// What "select by" keeps of a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectBy {
    /// The notes on one key.
    Pitch(u8),
    /// The notes played at least this hard.
    VelocityAtLeast(u8),
    /// Every nth note in time, from the `from`th (counting from 0).
    EveryNth { n: usize, from: usize },
}

/// The notes at `picked` that `by` keeps.
#[must_use]
pub fn select_by(notes: &[NoteSnapshot], picked: &[usize], by: SelectBy) -> Vec<usize> {
    match by {
        SelectBy::Pitch(p) => picked.iter().copied().filter(|&i| notes.get(i).is_some_and(|n| n.note == p)).collect(),
        SelectBy::VelocityAtLeast(v) => {
            picked.iter().copied().filter(|&i| notes.get(i).is_some_and(|n| n.velocity >= v)).collect()
        }
        SelectBy::EveryNth { n, from } => {
            let mut order: Vec<usize> = picked.iter().copied().filter(|&i| i < notes.len()).collect();
            order.sort_by_key(|&i| (notes[i].start_tick, notes[i].note));
            let n = n.max(1);
            order.into_iter().enumerate().filter(|(k, _)| *k % n == from % n).map(|(_, i)| i).collect()
        }
    }
}
