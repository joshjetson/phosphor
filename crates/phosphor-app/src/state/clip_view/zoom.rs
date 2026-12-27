//! The roll's window on its clip: how much of the clip it shows (the
//! zoom), where it starts, and the playhead it follows while the song
//! plays.
//!
//! The roll used to show as many columns as fit three cells wide, so a
//! clip longer than a few bars was a long walk with `l`. The window keeps
//! that as its opening width, and `z` / `Z` step it through a ladder of
//! spans — a beat up to 128 bars, then the whole clip — as the lanes'
//! `z` / `Z` step theirs. Zoomed out past a cell a column, one cell
//! stands for several columns and the cursor steps a cell at a time: the
//! step follows the zoom, the snap grid stays as the player set it.
//!
//! Where the player is looking, not part of the song: never on the undo
//! stack, never saved.

use super::PianoRollState;
use crate::state::timeline_view::ZOOMS;

/// The beats the two closest zoom levels hold, before the bars of
/// [`ZOOMS`] take over.
const BEATS: [usize; 2] = [1, 2];

/// How many rungs the zoom ladder has.
const LEVELS: usize = BEATS.len() + ZOOMS.len();

/// The cells a column takes, at least, for the header to number every
/// column — and the width the roll opens at. Narrower, it numbers bars.
const NUMBERED_COLUMN_CELLS: usize = 3;

/// How much of the clip the roll shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RollZoom {
    /// As the roll has always opened: as many columns as fit three cells
    /// wide.
    #[default]
    Auto,
    /// A rung of the ladder, closest first: one beat, two, then the bars
    /// of [`ZOOMS`].
    Level(usize),
    /// A span the player picked out — a highlight zoomed to, the overview
    /// box's edge dragged — as a number of columns.
    Columns(usize),
    /// The whole clip, however long it is: moving to another clip still
    /// shows all of that one.
    Fit,
}

impl RollZoom {
    /// What the header and the status line call it: "1 beat", "8 bars",
    /// "whole clip". The opening width has no name — it is not a zoom the
    /// player chose.
    #[must_use]
    pub fn words(self) -> Option<String> {
        match self {
            Self::Auto => None,
            Self::Level(i) if i < BEATS.len() => {
                let beats = BEATS[i];
                Some(format!("{beats} beat{}", if beats == 1 { "" } else { "s" }))
            }
            Self::Level(i) => Some(crate::state::bar_count_words(ZOOMS[(i - BEATS.len()).min(ZOOMS.len() - 1)])),
            Self::Columns(_) => Some("selection".to_string()),
            Self::Fit => Some("whole clip".to_string()),
        }
    }
}

/// What `w` did, for the words that say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whole {
    /// Zoomed to the whole clip.
    Clip,
    /// Zoomed to the highlighted columns.
    Selection,
    /// Back to the zoom and place before the last `w`.
    Back,
}

/// The window laid onto `cells` screen cells: the first column shown, how
/// many columns, and where each one lands. Columns three cells wide or
/// more are whole cells each, as the roll has always drawn them (the
/// cells trimmed to fit); narrower, they are spread over every cell, and
/// one cell may stand for several.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RollWindow {
    pub first: usize,
    pub cols: usize,
    pub cells: usize,
}

impl RollWindow {
    #[must_use]
    pub fn new(first: usize, cols: usize, cells: usize) -> Self {
        let cols = cols.max(1);
        let cells = if cells >= NUMBERED_COLUMN_CELLS * cols { cells / cols * cols } else { cells };
        Self { first, cols, cells }
    }

    /// The cells each column takes when they are whole cells.
    #[must_use]
    pub fn col_w(&self) -> Option<usize> {
        (self.cells >= self.cols && self.cells.is_multiple_of(self.cols)).then(|| self.cells / self.cols)
    }

    /// Whether the header numbers columns, rather than the bars: each
    /// column whole cells, at least three.
    #[must_use]
    pub fn numbers_columns(&self) -> bool {
        self.col_w().is_some_and(|w| w >= NUMBERED_COLUMN_CELLS)
    }

    /// Every how many columns the header writes a number, so the numbers
    /// never run together: every column while each is wider than the
    /// longest number on screen, else every second or fourth — counted
    /// from column 1, so the numbered ones stay put as the window scrolls.
    #[must_use]
    pub fn number_every(&self) -> usize {
        let room = (self.first + self.cols).to_string().len() + 1;
        let w = self.col_w().unwrap_or(1).max(1);
        [1, 2, 4, 8].into_iter().find(|k| k * w >= room).unwrap_or(16)
    }

    /// The cell column `col` starts in, from the window's left edge —
    /// negative off the left, `cells` or more off the right.
    #[must_use]
    pub fn x_of(&self, col: usize) -> i64 {
        let off = col as i128 - self.first as i128;
        (off * self.cells as i128).div_euclid(self.cols as i128) as i64
    }

    /// The column under cell `x`: where a cell stands for several, the
    /// first of them that starts in it — the one [`Self::span`] puts there.
    #[must_use]
    pub fn col_at(&self, x: usize) -> usize {
        let (x, cols, cells) = (x as u128, self.cols as u128, self.cells.max(1) as u128);
        let off = if cells >= cols { x * cols / cells } else { (x * cols).div_ceil(cells) };
        self.first + off as usize
    }

    /// The cells column `col` covers, at least one, when it is on screen.
    #[must_use]
    pub fn span(&self, col: usize) -> Option<(usize, usize)> {
        if col < self.first || col >= self.first + self.cols {
            return None;
        }
        let x0 = self.x_of(col).max(0) as usize;
        let x1 = (self.x_of(col + 1).max(0) as usize).max(x0 + 1).min(self.cells.max(1));
        Some((x0.min(x1 - 1), x1))
    }

    /// Where the window starts and how much it holds, as fractions of a
    /// clip of `count` columns: what notes, ghosts and the playhead are
    /// placed by.
    #[must_use]
    pub fn fracs(&self, count: usize) -> (f64, f64) {
        let count = count.max(1) as f64;
        (self.first as f64 / count, self.cols as f64 / count)
    }
}

impl PianoRollState {
    /// The columns a rung of the ladder holds.
    fn level_columns(&self, level: usize) -> usize {
        let subs = self.grid.subdivisions_per_beat();
        let bar = if self.bar_columns > 0.0 { self.bar_columns } else { 4.0 * subs };
        let cols = match BEATS.get(level) {
            Some(&beats) => beats as f64 * subs,
            None => ZOOMS[(level - BEATS.len()).min(ZOOMS.len() - 1)] as f64 * bar,
        };
        (cols.round() as usize).max(1)
    }

    /// How many columns the zoom shows across `cells` cells.
    #[must_use]
    pub fn shown_columns(&self, cells: usize) -> usize {
        let count = self.column_count.max(1);
        match self.zoom {
            super::RollZoom::Auto => (cells / NUMBERED_COLUMN_CELLS).max(1).min(count),
            super::RollZoom::Level(i) => self.level_columns(i).min(count),
            super::RollZoom::Columns(n) => n.clamp(1, count),
            super::RollZoom::Fit => count,
        }
    }

    /// The window laid onto `cells` cells, its start kept inside the clip.
    #[must_use]
    pub fn time_window(&self, cells: usize) -> RollWindow {
        let cols = self.shown_columns(cells);
        let first = self.scroll_x.min(self.column_count.max(1) - cols);
        RollWindow::new(first, cols, cells)
    }

    /// Bring the columns shown and the start in line with the zoom and the
    /// width the layout measured. Called once a layout, and after every
    /// change of zoom.
    pub fn relayout(&mut self) {
        self.visible_columns = self.shown_columns(self.grid_cells);
        self.scroll_x = self.scroll_x.min(self.column_count.max(1) - self.visible_columns);
    }

    /// Whether the digits ask for a bar rather than jump to a column: only
    /// zoomed out so far that a cell stands for more than one grid step,
    /// where a column is too small to aim at. At the opening width and
    /// closer they jump to columns, as they always have.
    #[must_use]
    pub fn digits_go_to_bars(&self) -> bool {
        self.step() > 1
    }

    /// How many columns the cursor steps: one, or zoomed out past a cell a
    /// column, the columns a cell stands for — so a press always moves
    /// something on screen.
    #[must_use]
    pub fn step(&self) -> usize {
        if self.grid_cells == 0 {
            return 1;
        }
        self.visible_columns.div_ceil(self.grid_cells).max(1)
    }

    /// `z` / `Z`: one rung closer or further out, about `anchor` — a
    /// column that stays where it was on screen. Out past the last rung
    /// that is shorter than the clip is the whole clip. Answers whether
    /// anything changed.
    pub fn zoom_step(&mut self, closer: bool, anchor: usize) -> bool {
        let now = self.visible_columns.max(1);
        let count = self.column_count.max(1);
        let target = if closer {
            (0..LEVELS).rev().find(|&i| self.level_columns(i) < now).map(super::RollZoom::Level)
        } else {
            match (0..LEVELS).find(|&i| self.level_columns(i) > now) {
                Some(i) if self.level_columns(i) < count => Some(super::RollZoom::Level(i)),
                _ if now < count => Some(super::RollZoom::Fit),
                _ => None,
            }
        };
        let Some(zoom) = target else { return false };
        self.zoom_back = None;
        self.rezoom(zoom, anchor);
        true
    }

    /// Change to `zoom`, keeping `anchor` where it sat on screen. The bar
    /// rungs start on a bar line, so zooming in and back out lands on the
    /// view it left.
    fn rezoom(&mut self, zoom: super::RollZoom, anchor: usize) {
        let (old_first, old_cols) = (self.scroll_x, self.visible_columns.max(1));
        let into = anchor.saturating_sub(old_first).min(old_cols) as i64;
        self.zoom = zoom;
        self.relayout();
        let cols = self.visible_columns as i64;
        let mut first = anchor as i64 - into * cols / old_cols as i64;
        if matches!(zoom, super::RollZoom::Level(i) if i >= BEATS.len()) && self.bar_columns >= 1.0 {
            // Back to a bar line, and on by whole bars while that left the
            // anchor past the right edge: still on a bar line, the anchor
            // in view.
            let bar = self.bar_columns;
            let mut start = (first as f64 / bar).floor() * bar;
            while anchor as f64 >= start + cols as f64 {
                start += bar;
            }
            first = start as i64;
        }
        // Never lose the anchor, whatever the rounding.
        let first = first.clamp(anchor as i64 + 1 - cols, anchor as i64);
        self.place(first);
    }

    /// Start the window at `first`, kept inside the clip.
    fn place(&mut self, first: i64) {
        let last = (self.column_count.max(1) - self.visible_columns.min(self.column_count.max(1))) as i64;
        self.scroll_x = first.clamp(0, last) as usize;
    }

    /// `w`: the whole clip — or the highlighted columns, when there are
    /// some — and pressed again, back to the zoom and place before.
    pub fn toggle_whole(&mut self) -> Whole {
        if let Some((zoom, first)) = self.zoom_back.take() {
            self.zoom = zoom;
            self.relayout();
            self.place(first as i64);
            return Whole::Back;
        }
        self.zoom_back = Some((self.zoom, self.scroll_x));
        let (zoom, first, what) = match self.highlight_range() {
            Some((s, e)) => (super::RollZoom::Columns(e + 1 - s), s, Whole::Selection),
            None => (super::RollZoom::Fit, 0, Whole::Clip),
        };
        self.zoom = zoom;
        self.relayout();
        self.place(first as i64);
        what
    }

    /// The player moved the window by hand — the wheel, the overview, a
    /// page key, a bar typed: start it at `first` and stop following the
    /// playhead until the next play or `g`. The cursor, while it is free
    /// to walk, comes along into the window rather than being left off
    /// screen; a held column or note stays where it is.
    pub fn scroll_to(&mut self, first: i64) {
        self.place(first);
        self.follow_paused = true;
        let free = self.focus == super::PianoRollFocus::Navigation && !self.highlight_locked && !self.edit_mode;
        if free {
            let last = self.scroll_x + self.visible_columns.max(1) - 1;
            self.column = self.column.clamp(self.scroll_x, last.min(self.column_count.max(1) - 1));
        }
    }

    /// Scroll by `delta` columns.
    pub fn scroll_by(&mut self, delta: i64) {
        self.scroll_to(self.scroll_x as i64 + delta);
    }

    /// The columns a notch of the wheel scrolls: an eighth of the window,
    /// never less than a cell.
    #[must_use]
    pub fn wheel_columns(&self) -> usize {
        (self.visible_columns / 8).max(self.step())
    }

    /// PageDown / PageUp: a window on or back, keeping a bar of what was
    /// on screen so the eye has something to hold on to.
    pub fn page(&mut self, forward: bool) {
        let cols = self.visible_columns.max(1);
        let keep = (self.bar_columns.round() as usize).min(cols / 2);
        let by = (cols - keep).max(1) as i64;
        self.scroll_by(if forward { by } else { -by });
    }

    /// Centre the window on `col`: a click on the overview strip.
    pub fn centre_on(&mut self, col: usize) {
        self.scroll_to(col as i64 - (self.visible_columns / 2) as i64);
    }

    /// Show `cols` columns from `first`: the overview box's edge dragged.
    pub fn show_span(&mut self, first: usize, cols: usize) {
        self.zoom = super::RollZoom::Columns(cols.max(1));
        self.zoom_back = None;
        self.relayout();
        self.scroll_to(first as i64);
    }

    /// Home / End: the cursor to the clip's first or last column.
    pub fn cursor_to_edge(&mut self, end: bool) {
        self.column = if end { self.column_count.max(1) - 1 } else { 0 };
        self.ensure_column_visible();
    }

    /// The cursor on `col`, the window starting there: a bar typed, the
    /// start of another clip.
    pub fn go_to_column(&mut self, col: usize) {
        self.column = col.min(self.column_count.max(1) - 1);
        self.scroll_to(self.column as i64);
    }

    /// A frame while the song plays at column `playhead` of the clip
    /// (`None` when stopped, or outside the clip): the window turns a page
    /// when the playhead leaves it, as the lanes do. A play starting puts
    /// a paused follow back on.
    pub fn follow_playhead(&mut self, playing: bool, playhead: Option<usize>) {
        if playing && !self.was_playing {
            self.follow_paused = false;
        }
        self.was_playing = playing;
        let Some(col) = playhead.filter(|_| playing && self.follow && !self.follow_paused) else { return };
        let cols = self.visible_columns.max(1);
        if col < self.scroll_x || col >= self.scroll_x + cols {
            self.place((col / cols * cols) as i64);
        }
    }

    /// Whether the song is playing past a window the player scrolled away
    /// from: the header says so, and that `g` follows again. Stopped there
    /// is nothing to follow, and the next play follows anyway.
    #[must_use]
    pub fn follow_is_paused(&self) -> bool {
        self.follow && self.follow_paused && self.was_playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::RollZoom;

    /// A 64-bar clip at 1/8 in 4/4 — 512 columns — laid onto 90 cells.
    fn long() -> PianoRollState {
        let mut pr = PianoRollState::new();
        pr.total_beats = 256;
        pr.update_column_count();
        pr.grid_cells = 90;
        pr.bar_columns = 8.0;
        pr.relayout();
        pr
    }

    #[test]
    fn the_opening_width_is_three_cells_a_column() {
        let pr = long();
        assert_eq!(pr.column_count, 512);
        assert_eq!(pr.visible_columns, 30);
        let w = pr.time_window(90);
        assert_eq!(w.col_w(), Some(3));
        assert!(w.numbers_columns());
        assert_eq!(pr.step(), 1);
    }

    /// Every rung in and out keeps the cursor on screen, and out ends on
    /// the whole clip.
    #[test]
    fn zoom_keeps_the_cursor_in_view_and_ends_on_the_whole_clip() {
        let mut pr = long();
        pr.column = 300;
        pr.ensure_column_visible();
        let mut levels = 0;
        while pr.zoom_step(false, pr.column) {
            levels += 1;
            assert!((pr.scroll_x..pr.scroll_x + pr.visible_columns).contains(&pr.column), "out: lost the cursor");
        }
        assert_eq!(pr.zoom, RollZoom::Fit);
        assert_eq!(pr.visible_columns, 512);
        assert!(levels >= 3);
        while pr.zoom_step(true, pr.column) {
            assert!((pr.scroll_x..pr.scroll_x + pr.visible_columns).contains(&pr.column), "in: lost the cursor");
        }
        assert_eq!(pr.zoom, RollZoom::Level(0));
        assert_eq!(pr.visible_columns, 2, "one beat of eighths");
    }

    /// Zoomed out past a cell a column, a step is a cell's worth and the
    /// header numbers bars.
    #[test]
    fn zoomed_out_the_cursor_steps_a_cell() {
        let mut pr = long();
        pr.toggle_whole();
        assert_eq!(pr.visible_columns, 512);
        assert_eq!(pr.step(), 6);
        assert!(pr.digits_go_to_bars());
        assert!(!pr.time_window(90).numbers_columns(), "the header numbers bars");
        pr.move_column_right();
        assert_eq!(pr.column, 6);
    }

    #[test]
    fn whole_goes_to_the_selection_and_back() {
        let mut pr = long();
        pr.scroll_x = 40;
        pr.highlight_start = Some(64);
        pr.highlight_end = Some(79);
        assert_eq!(pr.toggle_whole(), Whole::Selection);
        assert_eq!((pr.scroll_x, pr.visible_columns), (64, 16));
        assert_eq!(pr.toggle_whole(), Whole::Back);
        assert_eq!((pr.scroll_x, pr.visible_columns, pr.zoom), (40, 30, RollZoom::Auto));
    }

    #[test]
    fn the_window_maps_cells_and_columns_both_ways() {
        let w = RollWindow::new(100, 512, 90);
        assert_eq!(w.col_w(), None);
        for x in 0..90 {
            let col = w.col_at(x);
            let (x0, x1) = w.span(col).unwrap();
            assert!((x0..x1).contains(&x), "cell {x} col {col} spans {x0}..{x1}");
        }
        let whole = RollWindow::new(0, 30, 91);
        assert_eq!((whole.cells, whole.col_w()), (90, Some(3)));
        assert_eq!(whole.span(4), Some((12, 15)));
    }

    /// A hand scroll pauses following; the next play start resumes it.
    #[test]
    fn following_turns_pages_until_the_player_scrolls() {
        let mut pr = long();
        pr.follow_playhead(true, Some(45));
        assert_eq!(pr.scroll_x, 30, "the page the playhead is on");
        pr.scroll_by(-30);
        assert!(pr.follow_paused);
        pr.follow_playhead(true, Some(70));
        assert_eq!(pr.scroll_x, 0, "paused: the view stays where the player put it");
        pr.follow_playhead(false, None);
        pr.follow_playhead(true, Some(70));
        assert_eq!(pr.scroll_x, 60, "a new play follows again");
    }
}
