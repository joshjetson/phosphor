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

/// The notes a highlight holds once an edit has carried them, as a set.
///
/// A highlight is drawn as a rectangle, but once its notes are moved it is
/// those notes, as a selection is in every DAW: carried onto another
/// note's row and on again, the rectangle would take that note in and
/// carry it too. So a move or a stretch writes down the notes it touched
/// and the highlight it left; while the highlight is still that one and
/// each note is still where the edit put it, the set is what the highlight
/// holds. Any other change — a new highlight, an undo, a note edited some
/// other way — and the rectangle speaks again.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carried {
    columns: Option<(usize, usize)>,
    rows: Option<(u8, u8)>,
    /// Each note, by its place in the clip, with the pitch and start the
    /// edit left it at.
    notes: Vec<(usize, u8, i64)>,
}

impl PianoRollState {
    /// The carried set, when it still stands for this highlight on `clip`.
    fn carried_set(&self, clip: &Clip) -> Option<&[(usize, u8, i64)]> {
        let c = &self.carried;
        let here = (c.columns, c.rows) == (self.highlight_range(), self.row_highlight_range());
        let stands = c.notes.iter().all(|&(i, p, s)| clip.notes.get(i).is_some_and(|n| (n.note, n.start_tick) == (p, s)));
        (here && stands && !c.notes.is_empty()).then_some(c.notes.as_slice())
    }

    /// Write down the notes an edit moved or stretched — each by its place
    /// in the clip, with the pitch and start it left them at — as what the
    /// highlight, as it now stands, holds.
    pub fn carry(&mut self, placed: Vec<(usize, u8, i64)>) {
        self.carried = Carried { columns: self.highlight_range(), rows: self.row_highlight_range(), notes: placed };
    }

    /// Whether note `i` of `clip` is in the highlight: in the set it has
    /// carried, or else inside its rectangle. Nothing is when nothing is
    /// highlighted.
    #[must_use]
    pub fn holds(&self, clip: &Clip, i: usize) -> bool {
        match self.carried_set(clip) {
            Some(set) => set.iter().any(|&(j, ..)| j == i),
            None => clip.notes.get(i).is_some_and(|n| self.inside(clip, n)),
        }
    }

    /// Whether `note` lies inside the highlight's rectangle.
    fn inside(&self, clip: &Clip, note: &NoteSnapshot) -> bool {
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
        match self.carried_set(clip) {
            Some(set) => set.iter().map(|&(i, ..)| i).collect(),
            None => (0..clip.notes.len()).filter(|&i| self.inside(clip, &clip.notes[i])).collect(),
        }
    }

    /// The notes of `clip` an edit made in column `col` of the velocity
    /// lane reaches: those that start there — of them, only the highlighted
    /// ones while notes are highlighted, so one voice of a chord can be
    /// shaped on its own.
    #[must_use]
    pub fn velocity_column(&self, clip: &Clip, col: usize) -> Vec<usize> {
        let mut notes = clip.notes_starting_in(col, self.column_count);
        if self.has_highlights() {
            let held = self.highlighted_notes(clip);
            notes.retain(|i| held.contains(i));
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
