//! The piano roll under the mouse.
//!
//! A click on an empty cell draws a note there — the roll's cursor put on
//! the cell and `n` pressed — and a drag straight on stretches it, the way
//! a pencil works in FL Studio. A click on a note highlights it, as Shift
//! with h, l, j and k highlights a column and a row; a drag carries the
//! highlight as h, l, j and k carry it, and a drag from the note's last
//! cell stretches it as the held highlight's `L` does. Ctrl and a drag
//! from empty space highlights the rectangle it spans, and a press on a
//! note inside a highlight carries all of it. The right button deletes the
//! note under it, as `d` deletes the highlight, and every note it is
//! dragged over.
//!
//! Each step goes through the functions those keys call, after the same
//! question the keys ask first — a frozen track, a clip with a frozen copy
//! — so a drag is refused exactly where a key would be.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::piano_roll::note_in_selection;
use super::*;
use crate::ui::hit::{Target, ViewTab};

/// The keys that turn a drag on empty space into a box of highlight:
/// Ctrl, as FL Studio has it — most terminals keep a Shift-drag for
/// selecting text — and Shift where the terminal passes it on.
const BOX_SELECT: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::SHIFT);

impl App {
    /// A press on the roll's grid or on one of its notes.
    pub(super) fn press_roll(&mut self, target: Target, event: &MouseEvent) {
        // A roll that takes the focus with this press grows its column
        // numbers over the rows, moving every row down one: a drag across
        // pitches waits for the next press, made on the roll as it then
        // stands. One along the columns alone can start now.
        let cv = &self.nav.clip_view;
        let focused = self.nav.focused_pane == Pane::ClipView
            && cv.focus == ClipViewFocus::PianoRoll
            && cv.clip_tab == ClipTab::PianoRoll;
        if !self.take_roll() {
            return;
        }
        let Some(cell) = self.roll_cell_at((event.column, event.row)) else { return };
        let right = matches!(event.kind, MouseEventKind::Down(MouseButton::Right));
        match target {
            Target::Note(i) | Target::NoteEnd(i) if right => {
                self.erase_note(i);
                // On over every note the drag crosses.
                if focused {
                    self.take_hold(Target::RollCell { col: cell.0 as u16, pitch: cell.1 as u8 }, event, cell);
                }
            }
            Target::Note(i) | Target::NoteEnd(i) => {
                let Some((start, _, pitch)) = self.note_place(i) else { return };
                // Inside a highlight, the press takes all of it.
                if !self.note_highlighted(i) {
                    self.highlight_note(i);
                }
                self.point_roll(start as usize, pitch);
                if focused || matches!(target, Target::NoteEnd(_)) {
                    let sounding = self.preview_note(pitch);
                    self.take_hold(target, event, cell).sounding = sounding;
                }
            }
            Target::RollCell { col, pitch } => {
                self.point_roll(usize::from(col), pitch);
                self.nav.clip_view.piano_roll.clear_all_highlights();
                if right && focused {
                    self.take_hold(target, event, cell);
                } else if event.modifiers.intersects(BOX_SELECT) {
                    self.band_roll(cell, cell);
                    if focused {
                        self.take_hold(target, event, cell);
                    }
                } else if !right {
                    self.draw_and_hold(event, cell);
                }
            }
            _ => {}
        }
    }

    /// The pointer moved with something on the roll held.
    pub(super) fn drag_roll(&mut self, grab: &mut Grab) {
        let Some(cell) = self.roll_cell_at(grab.at) else { return };
        match grab.target {
            _ if grab.button == MouseButton::Right => {
                if let Some(i) = self.note_at_cell(cell) {
                    self.erase_note(i);
                }
            }
            Target::RollCell { .. } => self.band_roll(grab.origin, cell),
            Target::Note(i) => self.carry_note(grab, i, cell),
            Target::NoteEnd(i) => self.stretch_note(grab, i, cell),
            _ => {}
        }
    }

    /// The roll ready for the mouse: its tab open and focused, the cursor
    /// back to browsing as Esc takes it from a held column or note, a held
    /// stretch let go and the grid given the keys back from the automation
    /// lane. Not on an audio clip, which has no notes, nor in edit mode,
    /// whose cursor is a note of its own.
    fn take_roll(&mut self) -> bool {
        self.open_tab(ViewTab::Main(ClipTab::PianoRoll));
        let cv = &self.nav.clip_view;
        let here = self.nav.focused_pane == Pane::ClipView
            && cv.focus == ClipViewFocus::PianoRoll
            && cv.clip_tab == ClipTab::PianoRoll
            && !cv.piano_roll.edit_mode
            && !self.nav.clip_view_is_audio();
        if here {
            let roll = &mut self.nav.clip_view.piano_roll;
            while roll.can_escape() {
                roll.escape();
            }
            roll.highlight_locked = false;
            roll.automation_focus = false;
        }
        here
    }

    /// The cell of the roll's grid under `at`, as the column and the pitch.
    fn roll_cell_at(&self, (x, y): (u16, u16)) -> Option<(i64, i64)> {
        match self.mouse.hits.at_where(x, y, |t| matches!(t, Target::RollRow { .. }))? {
            (_, Target::RollCell { col, pitch }) => Some((i64::from(col), i64::from(pitch))),
            _ => None,
        }
    }

    /// Note `i` of the open clip: the columns it starts and ends in, and
    /// its pitch.
    fn note_place(&self, i: usize) -> Option<(i64, i64, u8)> {
        let clip = self.nav.active_clip()?;
        let note = clip.notes.get(i)?;
        let columns = self.nav.clip_view.piano_roll.column_count;
        let column = |tick: i64| Self::column_of_tick(tick, columns, clip.content_ticks());
        Some((column(note.start_tick), column(note.end_tick() - 1), note.note))
    }

    /// The note sounding in `cell`, if any: a walk over the clip's notes,
    /// once a pass while the right button is dragged, never while drawing.
    fn note_at_cell(&self, (col, pitch): (i64, i64)) -> Option<usize> {
        let count = self.nav.active_clip()?.notes.len();
        (0..count).find(|&i| {
            self.note_place(i).is_some_and(|(start, end, p)| i64::from(p) == pitch && (start..=end).contains(&col))
        })
    }

    /// Whether note `i` is inside the highlight, by the rule every
    /// highlighted edit uses.
    fn note_highlighted(&self, i: usize) -> bool {
        let roll = &self.nav.clip_view.piano_roll;
        let (columns, rows) = (roll.highlight_range(), roll.row_highlight_range());
        let Some(clip) = self.nav.active_clip() else { return false };
        (columns.is_some() || rows.is_some())
            && clip.notes.get(i).is_some_and(|n| note_in_selection(n, clip.content_ticks(), columns, rows, roll.column_count))
    }

    /// Highlight note `i` alone: the columns it covers, on its row — what
    /// Shift with h, l and j or k would highlight around it.
    fn highlight_note(&mut self, i: usize) {
        if let Some((start, end, pitch)) = self.note_place(i) {
            self.band_roll((start, i64::from(pitch)), (end, i64::from(pitch)));
        }
    }

    /// The rectangle between two cells highlighted, columns and rows, with
    /// the cursor on the second.
    fn band_roll(&mut self, (c0, p0): (i64, i64), (c1, p1): (i64, i64)) {
        let roll = &mut self.nav.clip_view.piano_roll;
        roll.highlight_start = Some(c0.min(c1) as usize);
        roll.highlight_end = Some(c0.max(c1) as usize);
        roll.row_highlight_low = Some(p0.min(p1) as u8);
        roll.row_highlight_high = Some(p0.max(p1) as u8);
        self.point_roll(c1 as usize, p1 as u8);
    }

    /// The roll's cursor on a cell, where h, l, j and k would walk it.
    /// The cell was clicked, so it is on screen: the view stays put rather
    /// than scrolling as a walk to it would, which would slide the rows
    /// out from under a drag the press began.
    fn point_roll(&mut self, col: usize, pitch: u8) {
        let roll = &mut self.nav.clip_view.piano_roll;
        roll.column = col.min(roll.column_count.saturating_sub(1));
        roll.cursor_note = pitch;
    }

    /// `n` on the empty cell under the cursor, and the note it draws held
    /// by its end, so the drag that follows sets its length.
    fn draw_and_hold(&mut self, event: &MouseEvent, cell: (i64, i64)) {
        let count = self.nav.active_clip().map_or(0, |c| c.notes.len());
        self.press_code(KeyCode::Char('n'), KeyModifiers::NONE);
        // The note drawn is the one added last.
        let Some(i) = self.nav.active_clip().map(|c| c.notes.len()).filter(|&n| n > count).map(|n| n - 1) else {
            return;
        };
        self.highlight_note(i);
        let sounding = self.preview_note(cell.1 as u8);
        self.take_hold(Target::NoteEnd(i), event, cell).sounding = sounding;
    }

    /// `d` on note `i` alone.
    fn erase_note(&mut self, i: usize) {
        self.highlight_note(i);
        self.press_code(KeyCode::Char('d'), KeyModifiers::NONE);
    }

    /// Carry the highlight with note `i` to `cell`, as h, l, j and k carry
    /// it a grid step and a semitone at a time. How far the note has
    /// actually gone is read back from it, so a note stopped at the clip's
    /// edge, or pulled onto the grid, never leaves the pointer behind.
    fn carry_note(&mut self, grab: &mut Grab, i: usize, (col, pitch): (i64, i64)) {
        let Some((start, _, was)) = self.note_place(i) else { return };
        let columns = col - grab.origin.0 - grab.moved.0;
        let semitones = pitch - grab.origin.1 - grab.moved.1;
        if (columns, semitones) == (0, 0) || self.clip_view_edit_refused() {
            return;
        }
        self.move_highlighted_notes(columns as i32, semitones as i32);
        let Some((now, _, pitch)) = self.note_place(i) else { return };
        grab.moved.0 += now - start;
        grab.moved.1 += i64::from(pitch) - i64::from(was);
        // The note is heard where it lands.
        if let Some(old) = grab.sounding.filter(|&old| old != pitch) {
            self.play_live_note(old, false);
            self.play_live_note(pitch, true);
            grab.sounding = Some(pitch);
        }
    }

    /// Stretch the highlight with note `i`'s end to `cell`, a grid step at
    /// a time as the held highlight's `L` and `H` stretch it.
    fn stretch_note(&mut self, grab: &mut Grab, i: usize, (col, _): (i64, i64)) {
        let Some((_, end, _)) = self.note_place(i) else { return };
        let columns = col - grab.origin.0 - grab.moved.0;
        if columns == 0 || self.clip_view_edit_refused() {
            return;
        }
        let step = self.nav.clip_view.piano_roll.grid.step_ticks(Transport::PPQ);
        self.stretch_highlighted_notes(columns * step, true);
        if let Some((_, now, _)) = self.note_place(i) {
            grab.moved.0 += now - end;
        }
    }

    /// A note clicked is heard, as a note clicked in any roll is — not
    /// while recording, where it would be played into the take.
    fn preview_note(&mut self, pitch: u8) -> Option<u8> {
        if self.engine.transport.is_recording() || self.computer_keys_refusal().is_some() {
            return None;
        }
        self.play_live_note(pitch, true);
        Some(pitch)
    }
}
