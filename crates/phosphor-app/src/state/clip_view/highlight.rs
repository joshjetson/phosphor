//! Which notes the piano roll's highlight holds, and which notes start in
//! a column: the two ways the roll's edits pick their notes.

use phosphor_core::clip::NoteSnapshot;

use super::PianoRollState;
use crate::state::Clip;

/// Whether a note belongs to the highlighted column/row region — the one
/// membership rule every column/row operation shares. Column membership is
/// judged by the note's centre, in ticks, with doubled arithmetic so the
/// half-tick centre stays exact.
#[must_use]
pub fn note_in_selection(
    n: &NoteSnapshot,
    length_ticks: i64,
    col_range: Option<(usize, usize)>,
    row_range: Option<(u8, u8)>,
    col_count: usize,
) -> bool {
    let center2 = 2 * n.start_tick + n.duration_ticks;
    let in_col = col_range.is_none_or(|(cs, ce)| {
        let rs2 = 2 * (cs as i64 * length_ticks) / col_count.max(1) as i64;
        let re2 = 2 * ((ce + 1) as i64 * length_ticks) / col_count.max(1) as i64;
        center2 >= rs2 && center2 < re2
    });
    let in_row = row_range.is_none_or(|(lo, hi)| n.note >= lo && n.note <= hi);
    in_col && in_row
}

impl Clip {
    /// The notes that start in column `col` of a grid `col_count` wide.
    #[must_use]
    pub fn notes_starting_in(&self, col: usize, col_count: usize) -> Vec<usize> {
        let col_count = col_count.max(1);
        let (start, end) = (self.column_tick(col, col_count), self.column_tick(col + 1, col_count));
        self.notes.iter().enumerate().filter(|(_, n)| n.start_tick >= start && n.start_tick < end).map(|(i, _)| i).collect()
    }
}

impl PianoRollState {
    /// Whether `note` of `clip` is inside the highlight. Nothing is when
    /// nothing is highlighted.
    #[must_use]
    pub fn holds(&self, clip: &Clip, note: &NoteSnapshot) -> bool {
        let (columns, rows) = (self.highlight_range(), self.row_highlight_range());
        (columns.is_some() || rows.is_some())
            && note_in_selection(note, clip.content_ticks(), columns, rows, self.column_count)
    }

    /// The note of `clip` on the cursor's row that sounds in the cursor's
    /// column — the one note a key on the grid speaks of with nothing
    /// highlighted.
    #[must_use]
    pub fn note_under_cursor(&self, clip: &Clip) -> Option<usize> {
        let columns = self.column_count.max(1);
        let (start, end) = (clip.column_tick(self.column, columns), clip.column_tick(self.column + 1, columns));
        clip.notes.iter().position(|n| n.note == self.cursor_note && n.start_tick < end && n.end_tick() > start)
    }

    /// Every highlighted note of `clip`.
    #[must_use]
    pub fn highlighted_notes(&self, clip: &Clip) -> Vec<usize> {
        clip.notes.iter().enumerate().filter(|(_, n)| self.holds(clip, n)).map(|(i, _)| i).collect()
    }

    /// The notes of `clip` an edit made in column `col` of the velocity
    /// lane reaches: those that start there — of them, only the highlighted
    /// ones while notes are highlighted, so one voice of a chord can be
    /// shaped on its own.
    #[must_use]
    pub fn velocity_column(&self, clip: &Clip, col: usize) -> Vec<usize> {
        let mut notes = clip.notes_starting_in(col, self.column_count);
        if self.has_highlights() {
            notes.retain(|&i| self.holds(clip, &clip.notes[i]));
        }
        notes
    }

    /// The notes the velocity lane's keys reach: the whole highlight,
    /// moving together, or with nothing highlighted, the cursor column's.
    #[must_use]
    pub fn velocity_targets(&self, clip: &Clip) -> Vec<usize> {
        if self.has_highlights() {
            self.highlighted_notes(clip)
        } else {
            self.velocity_column(clip, self.column)
        }
    }
}
