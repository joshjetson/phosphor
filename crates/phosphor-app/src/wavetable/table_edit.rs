//! Editing an oscillator's table: `e` on its page (`-- TABLE --`).
//!
//! The cursor starts on the frame the position knob plays — edit what you
//! hear. h/l pick a frame (H/L eight at a time); `a` adds a copy of it
//! after it, `d` deletes it (asks), `y`/`p` copy one frame onto another,
//! J/K move it later or earlier. Enter holds the frame to draw on it, in
//! the automation lane's grammar: h/l walk its columns (64 by default, ``
//! ` `` 16 to 128), k/j raise and lower the column, and walking carries the
//! level along, drawing as it goes (`#` snaps levels to eighths). `n`
//! brings the frame to full level with no DC; `f` fills the copies after
//! the frame with an even crossfade to the next frame that differs — draw
//! a frame, add copies, draw the last copy, `f` on the first. `x` keeps
//! the table in the library, as on the page.
//!
//! A factory table becomes the oscillator's own at the first edit, under
//! its own name. Every edit is one undo step; a held ride of one frame, or
//! a drag, is one step however long.

use std::sync::Arc;

use phosphor_plugin::wavetable::{Wavetable, FRAME, MAX_FRAMES};

use super::gesture::{Mode, Step};
use super::user::{self, UserTable};
use crate::state::undo::UndoScope;
use crate::state::NavState;

/// The column counts the grid steps through.
pub const COLUMNS: [usize; 4] = [16, 32, 64, 128];

/// How far k/j move a column's level, and the snap's grid.
const LEVEL_STEP: f32 = 1.0 / 16.0;
const SNAP: f32 = 1.0 / 8.0;

/// The editor, open on one oscillator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableEdit {
    /// The track the editor was opened on: moving off it closes it.
    pub track: usize,
    pub osc: usize,
    pub frame: usize,
    /// h/l walk columns and k/j draw, rather than picking frames.
    pub held: bool,
    /// The undo mark the hold began at: everything drawn while the frame
    /// is held folds back to it, one step however slow the ride.
    pub mark: u64,
    pub column: usize,
    /// Which of [`COLUMNS`] the frame is drawn in.
    pub grid: usize,
    pub snap: bool,
    /// `d` has asked: y deletes the frame, anything else keeps it.
    pub asking: bool,
}

impl TableEdit {
    /// How many columns the frame is drawn in.
    #[must_use]
    pub fn columns(&self) -> usize {
        COLUMNS[self.grid]
    }
}

/// An oscillator's table as the editor shows it: the table that plays, and
/// — where it is the oscillator's own — the points as drawn, which the
/// editor shows and edits rather than the levelled table built from them.
#[derive(Debug, Clone)]
pub struct Editing {
    pub table: Arc<Wavetable>,
    pub drawn: Option<Arc<[f32]>>,
}

impl Editing {
    /// The frames' points end to end: as drawn, or the factory table's.
    #[must_use]
    pub fn points(&self) -> &[f32] {
        self.drawn.as_deref().unwrap_or_else(|| self.table.cycles())
    }

    #[must_use]
    pub fn frames(&self) -> usize {
        self.points().len() / FRAME
    }

    /// Frame `i`'s points.
    #[must_use]
    pub fn frame(&self, i: usize) -> &[f32] {
        &self.points()[i * FRAME..(i + 1) * FRAME]
    }
}

/// A table's frames as points, for editing: its name, every frame's 2048
/// points end to end, and its blend.
#[derive(Debug, Clone, PartialEq)]
pub struct Frames {
    pub name: String,
    pub points: Vec<f32>,
    pub smooth: bool,
}

impl Frames {
    #[must_use]
    pub fn count(&self) -> usize {
        self.points.len() / FRAME
    }

    /// Frame `i`'s points.
    #[must_use]
    pub fn frame(&self, i: usize) -> &[f32] {
        &self.points[i * FRAME..(i + 1) * FRAME]
    }

    fn frame_mut(&mut self, i: usize) -> &mut [f32] {
        &mut self.points[i * FRAME..(i + 1) * FRAME]
    }

    /// Column `c` of `columns` across a frame: its points' range.
    fn column(c: usize, columns: usize) -> std::ops::Range<usize> {
        let width = FRAME / columns;
        c * width..(c + 1) * width
    }

    /// The level of column `c` of `columns` in frame `i`.
    #[must_use]
    pub fn column_level(&self, i: usize, c: usize, columns: usize) -> f32 {
        Self::level_in(self.frame(i), c, columns)
    }

    /// The level of column `c` of `columns` across a frame's points: their
    /// mean.
    #[must_use]
    pub fn level_in(frame: &[f32], c: usize, columns: usize) -> f32 {
        let span = &frame[Self::column(c, columns)];
        span.iter().sum::<f32>() / span.len() as f32
    }
}

impl NavState {
    /// `e` on an oscillator page: edit its table, on the frame its position
    /// knob plays.
    pub fn open_table_edit(&mut self) -> Step {
        let Some(o) = self.osc_page_here() else { return Step::default() };
        let Some(frames) = self.table_frames(o) else { return Step::default() };
        let position = self.wavetable_panel().map_or(0.0, |p| p[phosphor_dsp::wavetable::panel::osc_param(o, phosphor_dsp::wavetable::panel::osc::POS)]);
        let frame = (position * (frames.count() - 1) as f32).round() as usize;
        let track = self.track_cursor;
        self.wavetable_mod.mode =
            Mode::Table(TableEdit { track, osc: o, frame, held: false, mark: 0, column: 0, grid: 2, snap: false, asking: false });
        Step::say("editing the table \u{00b7} h/l a frame \u{00b7} enter draws on it \u{00b7} a adds \u{00b7} d deletes \u{00b7} esc leaves")
    }

    /// The editor, while it is open.
    #[must_use]
    pub fn table_edit(&self) -> Option<TableEdit> {
        match self.wavetable_mod.mode {
            Mode::Table(edit) => Some(edit),
            _ => None,
        }
    }

    /// The cursor's frame kept inside the table after anything that may
    /// have shortened it — an undo of an added frame, another table
    /// imported — so the editor never points past the end.
    pub(super) fn keep_table_cursor_inside(&mut self) {
        let Some(edit) = self.table_edit() else { return };
        let frames = self.table_here(edit.osc).map_or(1, |t| t.frames());
        if let Some(edit) = self.table_edit_mut() {
            edit.frame = edit.frame.min(frames - 1);
        }
    }

    fn table_edit_mut(&mut self) -> Option<&mut TableEdit> {
        match &mut self.wavetable_mod.mode {
            Mode::Table(edit) => Some(edit),
            _ => None,
        }
    }

    /// Oscillator `o`'s table as the editor shows it, without a copy.
    #[must_use]
    pub fn table_here(&self, o: usize) -> Option<Editing> {
        let params = self.wavetable_panel()?;
        let user = &self.tracks[self.track_cursor].user_tables;
        let table = user::tables_of(params, user).into_iter().nth(o)?;
        let drawn = user::active(params, user, o).and_then(|u| u.points().cloned());
        Some(Editing { table, drawn })
    }

    /// Oscillator `o`'s table as frames to edit.
    #[must_use]
    pub fn table_frames(&self, o: usize) -> Option<Frames> {
        let here = self.table_here(o)?;
        Some(Frames { name: here.table.name().to_string(), points: here.points().to_vec(), smooth: here.table.smooth() })
    }

    /// The editor and the frames it is on.
    fn editing_table(&self) -> Option<(TableEdit, Frames)> {
        let edit = self.table_edit()?;
        Some((edit, self.table_frames(edit.osc)?))
    }

    /// h/l (H/L with 8) with nothing held: another frame.
    pub fn move_table_frame(&mut self, delta: i32) {
        let Some((_, frames)) = self.editing_table() else { return };
        if let Some(edit) = self.table_edit_mut() {
            edit.frame = (edit.frame as i32 + delta).clamp(0, frames.count() as i32 - 1) as usize;
            edit.asking = false;
        }
    }

    /// Enter: hold the frame to draw on it, or let it go — the ride's one
    /// undo step closed, so the next is a step of its own.
    pub fn hold_table_frame(&mut self) {
        let Some(edit) = self.table_edit() else { return };
        let mark = if edit.held {
            self.end_undo_gesture();
            0
        } else {
            self.begin_undo_gesture()
        };
        if let Some(edit) = self.table_edit_mut() {
            edit.held = !edit.held;
            edit.mark = mark;
        }
    }

    /// Esc: let go of a held frame or a question, or leave the editor.
    pub fn back_out_of_table(&mut self) {
        match self.table_edit() {
            Some(edit) if edit.held => self.hold_table_frame(),
            Some(edit) if edit.asking => {
                if let Some(edit) = self.table_edit_mut() {
                    edit.asking = false;
                }
            }
            Some(_) => self.wavetable_mod.mode = Mode::Off,
            None => {}
        }
    }

    /// `#`: level snap on or off.
    pub fn toggle_table_snap(&mut self) -> Step {
        let Some(edit) = self.table_edit_mut() else { return Step::default() };
        edit.snap = !edit.snap;
        Step::say(if edit.snap { "snap on \u{00b7} levels in eighths" } else { "snap off" })
    }

    /// `` ` ``: the next column count.
    pub fn cycle_table_grid(&mut self) -> Step {
        let Some(edit) = self.table_edit_mut() else { return Step::default() };
        let column = edit.column as f32 / edit.columns() as f32;
        edit.grid = (edit.grid + 1) % COLUMNS.len();
        edit.column = (column * edit.columns() as f32) as usize;
        Step::say(format!("{} columns", edit.columns()))
    }

    /// h/l with a frame held: the next column, carrying the level along —
    /// drawing it there — as one ride of the frame.
    pub fn walk_table_column(&mut self, delta: i32) -> Step {
        let Some((edit, frames)) = self.editing_table() else { return Step::default() };
        let level = frames.column_level(edit.frame, edit.column, edit.columns());
        let column = (edit.column as i32 + delta).clamp(0, edit.columns() as i32 - 1) as usize;
        if let Some(e) = self.table_edit_mut() {
            e.column = column;
        }
        self.set_column(edit.frame, column, level, true)
    }

    /// k/j with a frame held: the column raised or lowered `steps`.
    pub fn raise_table_column(&mut self, steps: i32) -> Step {
        let Some((edit, frames)) = self.editing_table() else { return Step::default() };
        let level = frames.column_level(edit.frame, edit.column, edit.columns()) + steps as f32 * LEVEL_STEP;
        self.set_column(edit.frame, edit.column, level, true)
    }

    /// Column `column` of frame `frame` set to `level` (snapped with snap
    /// on), as a ride or a step.
    fn set_column(&mut self, frame: usize, column: usize, level: f32, ride: bool) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        let level = if edit.snap { (level / SNAP).round() * SNAP } else { level }.clamp(-1.0, 1.0);
        let range = Frames::column(column, edit.columns());
        frames.frame_mut(frame)[range].fill(level);
        self.commit_frames(edit.osc, &frames, "draw on a frame", ride)
    }

    /// The columns from place `x0` to `x1` (0..1 across the frame) drawn
    /// from level `y0` to `y1`, in a line: a drag between two pointer
    /// positions, every column between them drawn.
    pub fn draw_table_line(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        let columns = edit.columns();
        let col = |x: f32| ((x * columns as f32) as usize).min(columns - 1);
        let (c0, c1) = (col(x0), col(x1));
        let steps = c0.abs_diff(c1).max(1);
        for k in 0..=c0.abs_diff(c1) {
            let t = k as f32 / steps as f32;
            let c = if c1 >= c0 { c0 + k } else { c0 - k };
            let level = y0 + (y1 - y0) * t;
            let level = if edit.snap { (level / SNAP).round() * SNAP } else { level }.clamp(-1.0, 1.0);
            frames.frame_mut(edit.frame)[Frames::column(c, columns)].fill(level);
        }
        if let Some(e) = self.table_edit_mut() {
            e.column = c1;
        }
        self.commit_frames(edit.osc, &frames, "draw on a frame", true)
    }

    /// `a`: a copy of the frame after it, the cursor onto the copy.
    pub fn add_table_frame(&mut self) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        if frames.count() >= MAX_FRAMES {
            return Step::say(format!("a table holds {MAX_FRAMES} frames \u{00b7} d takes one away"));
        }
        let copy = frames.frame(edit.frame).to_vec();
        let at = (edit.frame + 1) * FRAME;
        frames.points.splice(at..at, copy);
        let step = self.commit_frames(edit.osc, &frames, "add a frame", false);
        if let Some(e) = self.table_edit_mut() {
            e.frame += 1;
        }
        step
    }

    /// `d`: ask to delete the frame.
    pub fn ask_delete_table_frame(&mut self) -> Step {
        let Some((edit, frames)) = self.editing_table() else { return Step::default() };
        if frames.count() <= 1 {
            return Step::say("the last frame stays \u{00b7} draw on it instead");
        }
        if let Some(e) = self.table_edit_mut() {
            e.asking = true;
        }
        Step::say(format!("delete frame {}? y/n", edit.frame + 1))
    }

    /// Whether `d` is waiting for its y/n.
    #[must_use]
    pub fn asking_to_delete_frame(&self) -> bool {
        self.table_edit().is_some_and(|e| e.asking)
    }

    /// The answer to `d`.
    pub fn answer_delete_table_frame(&mut self, yes: bool) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        if let Some(e) = self.table_edit_mut() {
            e.asking = false;
        }
        if !yes || frames.count() <= 1 {
            return Step::say("kept");
        }
        frames.points.drain(edit.frame * FRAME..(edit.frame + 1) * FRAME);
        let step = self.commit_frames(edit.osc, &frames, "delete a frame", false);
        if let Some(e) = self.table_edit_mut() {
            e.frame = e.frame.min(frames.count() - 1);
        }
        step
    }

    /// `y`: copy the frame.
    pub fn copy_table_frame(&mut self) -> Step {
        let Some((edit, frames)) = self.editing_table() else { return Step::default() };
        self.wavetable_mod.copied_frame = Some(Arc::from(frames.frame(edit.frame)));
        Step::say(format!("frame {} copied \u{00b7} p pastes it over another", edit.frame + 1))
    }

    /// `p`: the copied frame over this one.
    pub fn paste_table_frame(&mut self) -> Step {
        let Some(copied) = self.wavetable_mod.copied_frame.clone() else {
            return Step::say("nothing copied \u{00b7} y on a frame copies it");
        };
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        frames.frame_mut(edit.frame).copy_from_slice(&copied);
        self.commit_frames(edit.osc, &frames, "paste a frame", false)
    }

    /// J/K: the frame moved later or earlier, the cursor with it.
    pub fn shift_table_frame(&mut self, later: bool) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        let to = if later { edit.frame + 1 } else { edit.frame.wrapping_sub(1) };
        if to >= frames.count() {
            return Step::default();
        }
        let (a, b) = (edit.frame.min(to), edit.frame.max(to));
        let (head, tail) = frames.points.split_at_mut(b * FRAME);
        head[a * FRAME..(a + 1) * FRAME].swap_with_slice(&mut tail[..FRAME]);
        let step = self.commit_frames(edit.osc, &frames, "move a frame", false);
        if let Some(e) = self.table_edit_mut() {
            e.frame = to;
        }
        step
    }

    /// `n`: the frame at full level with its DC taken out.
    pub fn normalise_table_frame(&mut self) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        let frame = frames.frame_mut(edit.frame);
        let mean = frame.iter().sum::<f32>() / FRAME as f32;
        frame.iter_mut().for_each(|p| *p -= mean);
        let peak = frame.iter().fold(0.0f32, |m, p| m.max(p.abs()));
        if peak > 0.0 {
            frame.iter_mut().for_each(|p| *p /= peak);
        }
        self.commit_frames(edit.osc, &frames, "normalise a frame", false)
    }

    /// `f`: the copies after the frame filled with an even crossfade to the
    /// next frame that differs.
    pub fn fill_table_frames(&mut self) -> Step {
        let Some((edit, mut frames)) = self.editing_table() else { return Step::default() };
        let from = edit.frame;
        let to = (from + 1..frames.count()).find(|&j| frames.frame(j) != frames.frame(from));
        let Some(to) = to.filter(|&to| to > from + 1) else {
            return Step::say("f fills copies: add some after this frame with a, draw the last, then f here");
        };
        let (start, end) = (frames.frame(from).to_vec(), frames.frame(to).to_vec());
        for j in from + 1..to {
            let t = (j - from) as f32 / (to - from) as f32;
            for (p, (a, b)) in frames.frame_mut(j).iter_mut().zip(start.iter().zip(&end)) {
                *p = a + (b - a) * t;
            }
        }
        let step = self.commit_frames(edit.osc, &frames, "fill between frames", false);
        Step { say: Some(format!("frames {} to {} filled", from + 2, to)), ..step }
    }

    /// `frames` made oscillator `osc`'s own table, as one undo step — or,
    /// with `ride` while the frame is held, folded into the hold's step.
    fn commit_frames(&mut self, osc: usize, frames: &Frames, label: &'static str, ride: bool) -> Step {
        let place = self.table_place(osc);
        let table = match user::from_points(&frames.name, &frames.points, FRAME, frames.smooth, place) {
            Ok(table) => table,
            Err(e) => return Step::say(e),
        };
        self.put_user_table_as(osc, table, label);
        if let Some(edit) = self.table_edit().filter(|e| ride && e.held) {
            let mark = self.fold_undo_since(edit.mark);
            if let Some(edit) = self.table_edit_mut() {
                edit.mark = mark;
            }
        }
        Step::default()
    }

    /// `table` put on oscillator `o`, as an undo step labelled `label`.
    pub fn put_user_table_as(&mut self, o: usize, table: UserTable, label: &'static str) {
        if self.wavetable_panel().is_none() || o >= phosphor_dsp::wavetable::panel::OSCS {
            return;
        }
        let track_idx = self.track_cursor;
        let before = self.undo_checkpoint(UndoScope::SynthParams { track_idx });
        self.tracks[track_idx].user_tables[o] = Some(Arc::new(table));
        self.commit_undo(before, label);
    }
}

#[cfg(test)]
mod tests;
