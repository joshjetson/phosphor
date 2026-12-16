//! The piano roll's rows: every pitch, or — folded with `f` — only the
//! song key's notes and any pitch a note already sits on, so nothing in
//! the clip is ever hidden.
//!
//! The rows are a 128-bit set, one bit a pitch. Every cursor step, every
//! scroll and every drawn row walks it with a mask and a bit count — no
//! search — and with every bit set (unfolded) each walk is the semitone
//! step it always was. The fold follows the key, not the chords: it is a
//! view of the song's home scale, and it is view state, neither saved nor
//! undone.

use super::PianoRollState;
use crate::state::NavState;

/// Every pitch a row: the roll unfolded.
pub const ALL_ROWS: u128 = u128::MAX;

/// The rows a fold to the pitch classes in `key` shows over a clip whose
/// notes are `pitches`: every pitch in the key, and every pitch a note is
/// on whether it is in the key or not.
#[must_use]
pub fn fold_rows(key: u16, pitches: impl Iterator<Item = u8>) -> u128 {
    let mut rows = 0u128;
    for pitch in 0..128u8 {
        if key & (1 << (pitch % 12)) != 0 {
            rows |= 1 << pitch;
        }
    }
    for pitch in pitches {
        rows |= 1 << (pitch & 0x7F);
    }
    rows
}

impl NavState {
    /// Whether the roll's rows are pitches a fold can follow — not a drum
    /// kit's or a pad map's, whose rows are sounds.
    #[must_use]
    pub fn roll_is_pitched(&self) -> bool {
        self.active_clip_track().or_else(|| self.current_track()).is_some_and(|t| t.follow_refusal().is_none())
    }

    /// Bring the roll's rows up to date with the key and the clip, once a
    /// frame and after `f`: folded only while the song has a key and the
    /// track's notes are pitches. A key turned off unfolds the roll, so a
    /// key set again later never folds it by surprise.
    ///
    /// Folded, this is one pass over the clip's notes a frame — no more
    /// than drawing the roll costs — and unfolded none at all.
    pub fn refresh_piano_rows(&mut self) {
        let key = self.chords.key();
        if key.is_none() {
            self.clip_view.piano_roll.folded = false;
        }
        let rows = match key {
            Some(key) if self.clip_view.piano_roll.folded && self.roll_is_pitched() => {
                fold_rows(key.mask(), self.active_clip().into_iter().flat_map(|c| c.notes.iter().map(|n| n.note)))
            }
            _ => ALL_ROWS,
        };
        let roll = &mut self.clip_view.piano_roll;
        roll.rows = rows;
        // A cursor left on a row the fold took away lands on one it kept.
        if !roll.shows(roll.cursor_note) {
            roll.cursor_to_note(roll.cursor_note);
        }
    }
}

impl PianoRollState {
    /// Whether `note` has a row.
    #[must_use]
    pub fn shows(&self, note: u8) -> bool {
        note < 128 && self.rows & (1 << note) != 0
    }

    /// The nearest row above `note`.
    #[must_use]
    pub fn row_above(&self, note: u8) -> Option<u8> {
        if note >= 127 {
            return None;
        }
        let above = self.rows & (ALL_ROWS << (note + 1));
        (above != 0).then(|| above.trailing_zeros() as u8)
    }

    /// The nearest row below `note`.
    #[must_use]
    pub fn row_below(&self, note: u8) -> Option<u8> {
        let below = self.rows & ((1u128 << note.min(127)) - 1);
        (below != 0).then(|| (127 - below.leading_zeros()) as u8)
    }

    /// The lowest row the window shows: the bottom note, or the first row
    /// above it when the fold took it away.
    #[must_use]
    pub fn view_bottom_row(&self) -> u8 {
        if self.shows(self.view_bottom_note) {
            self.view_bottom_note
        } else {
            self.row_above(self.view_bottom_note).unwrap_or(self.view_bottom_note)
        }
    }

    /// The top row of a window `view_height` rows tall.
    #[must_use]
    pub fn view_top(&self) -> u8 {
        self.rows_up(self.view_bottom_row(), usize::from(self.view_height).saturating_sub(1))
    }

    /// Up to `count` rows from the bottom of the window, lowest first —
    /// the rows the roll draws.
    pub fn window(&self, count: usize) -> impl Iterator<Item = u8> + '_ {
        std::iter::successors(Some(self.view_bottom_row()).filter(|&n| self.shows(n)), |&n| self.row_above(n)).take(count)
    }

    /// Drag the window to keep the cursor's row in sight: the one rule a
    /// step, a jump and the note editor all scroll by.
    pub fn keep_cursor_in_view(&mut self) {
        if self.cursor_note < self.view_bottom_row() {
            self.view_bottom_note = self.cursor_note;
        } else if self.cursor_note > self.view_top() {
            self.view_bottom_note = self.rows_down(self.cursor_note, usize::from(self.view_height).saturating_sub(1));
        }
    }

    /// `count` rows above `note`, or the top row when there are fewer.
    fn rows_up(&self, note: u8, count: usize) -> u8 {
        (0..count).try_fold(note, |n, _| self.row_above(n).ok_or(n)).unwrap_or_else(|top| top)
    }

    /// `count` rows below `note`, or the bottom row when there are fewer.
    fn rows_down(&self, note: u8, count: usize) -> u8 {
        (0..count).try_fold(note, |n, _| self.row_below(n).ok_or(n)).unwrap_or_else(|bottom| bottom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C_MAJOR: u16 = phosphor_core::chord_vocab::scale_mask(0, phosphor_core::chord_vocab::scales::IONIAN);

    #[test]
    fn a_fold_keeps_the_key_and_every_note() {
        // F# is not in C major, but a note sits on it.
        let rows = fold_rows(C_MAJOR, [66u8].into_iter());
        assert!(rows & 1 << 60 != 0 && rows & 1 << 62 != 0, "C and D are in the key");
        assert!(rows & 1 << 61 == 0, "C# is not");
        assert!(rows & 1 << 66 != 0, "the row holding a note stays");
    }

    #[test]
    fn steps_walk_by_degree_when_folded_and_by_semitone_when_not() {
        let mut roll = PianoRollState::new();
        assert_eq!(roll.row_above(60), Some(61), "unfolded: a semitone");
        roll.rows = fold_rows(C_MAJOR, std::iter::empty());
        assert_eq!(roll.row_above(60), Some(62), "folded: C to D");
        assert_eq!(roll.row_below(60), Some(59), "C down to B");
        assert_eq!(roll.row_above(64), Some(65), "E to F, a half step in the key");
        assert_eq!(roll.row_above(127), None);
        assert_eq!(roll.row_below(0), None);
    }

    #[test]
    fn the_window_scrolls_by_rows() {
        let mut roll = PianoRollState::new();
        roll.set_view_height(4);
        roll.rows = fold_rows(C_MAJOR, std::iter::empty());
        roll.view_bottom_note = 61; // C#: not a row, the window starts on D
        assert_eq!(roll.window(4).collect::<Vec<_>>(), vec![62, 64, 65, 67]);
        assert_eq!(roll.view_top(), 67);
        roll.cursor_note = 71;
        roll.keep_cursor_in_view();
        assert_eq!(roll.window(4).collect::<Vec<_>>(), vec![65, 67, 69, 71], "B is the top row now");
    }
}
