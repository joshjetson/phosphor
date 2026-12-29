//! The tools that move notes up and down: fit to a scale, a step along
//! one, and the mirror image of a line.
//!
//! A scale is a mask of pitch classes, bit 0 = C — the song key's or the
//! chord track's, as `ChordMap::scale_at` gives it. An empty mask is no
//! scale: the chromatic one.

use phosphor_core::chord_map::nearest_in;
use phosphor_core::clip::NoteSnapshot;

fn in_mask(pitch: i32, mask: u16) -> bool {
    mask & (1 << pitch.rem_euclid(12)) != 0
}

/// The next note of `mask` above `note` (below, when not `up`) — a
/// semitone with no scale. A note off the scale goes to the scale note on
/// that side. `None` past the keyboard's end.
#[must_use]
pub fn scale_step(note: u8, mask: u16, up: bool) -> Option<u8> {
    let dir = if up { 1 } else { -1 };
    let mut p = i32::from(note) + dir;
    while (0..=127).contains(&p) {
        if mask & 0x0FFF == 0 || in_mask(p, mask) {
            return Some(p as u8);
        }
        p += dir;
    }
    None
}

/// Every note at `picked` to the nearest note of the scale in force where
/// it starts — `mask_at` gives it, by the note's tick in the clip. A tie
/// goes down, which keeps a bass line steady. Returns how many moved.
pub fn fit_to_scale(notes: &mut [NoteSnapshot], picked: &[usize], mask_at: impl Fn(i64) -> u16) -> usize {
    let mut moved = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let to = nearest_in(n.note, mask_at(n.start_tick));
        moved += usize::from(to != n.note);
        n.note = to;
    }
    moved
}

/// What an inversion turns about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pivot {
    /// The middle of the notes' range: the highest and lowest swap.
    Centre,
    /// A pitch — the cursor's row.
    Note(u8),
}

/// The notes at `picked` turned upside down about `pivot`: by semitones,
/// or with a scale by its steps, so the mirror stays in the key. Returns
/// how many moved. A note the mirror would take off the keyboard stays at
/// its end.
pub fn invert(notes: &mut [NoteSnapshot], picked: &[usize], pivot: Pivot, mask: u16) -> usize {
    let pitches: Vec<u8> = picked.iter().filter_map(|&i| notes.get(i).map(|n| n.note)).collect();
    let (Some(&lo), Some(&hi)) = (pitches.iter().min(), pitches.iter().max()) else { return 0 };
    // The keyboard as the scale's steps: every pitch with no scale.
    let scale: Vec<u8> = (0..=127u8).filter(|&p| mask & 0x0FFF == 0 || in_mask(i32::from(p), mask)).collect();
    let step_of = |p: u8| {
        let p = if mask & 0x0FFF == 0 { p } else { nearest_in(p, mask) };
        scale.iter().position(|&s| s >= p).unwrap_or(scale.len() - 1) as i64
    };
    // Twice the pivot, in steps, so the centre of an even span is exact.
    let twice = match pivot {
        Pivot::Centre => step_of(lo) + step_of(hi),
        Pivot::Note(p) => 2 * step_of(p),
    };
    let mut moved = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let step = (twice - step_of(n.note)).clamp(0, scale.len() as i64 - 1);
        let to = scale[step as usize];
        moved += usize::from(to != n.note);
        n.note = to;
    }
    moved
}
