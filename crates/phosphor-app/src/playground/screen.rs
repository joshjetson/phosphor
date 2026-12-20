//! The playground screen's own state: whether it is up, where its cursor
//! is, the add list and the clipboard. The screen's, not the song's — it
//! is never saved, and a song opened leaves it as it was.

use super::add::AddRow;
use super::Slot;

/// Where the keys are on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    /// The circles: h/j/k/l walk them.
    #[default]
    Grid,
    /// The mixer strip under them: h/l move the crossfader.
    Mixer,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub open: bool,
    pub focus: Focus,
    /// The circle under the cursor. One past the last is the add circle.
    pub cursor: usize,
    /// The first row of circles drawn.
    pub scroll: usize,
    /// Circles across a row, and rows on the screen, as the screen's size
    /// lays them out — what j and k step by and scroll to. Set before
    /// every key and frame, as the track pane's rows are.
    pub cols: usize,
    pub rows: usize,
    /// The add list while it is up: its rows, and the row under its cursor.
    pub adding: Option<(Vec<AddRow>, usize)>,
    /// The circle `y` copied, for `p`.
    pub clipboard: Option<Slot>,
    /// The circle a question or a name prompt is about, by its id — taken
    /// when it is asked, so the answer lands on that circle whatever the
    /// cursor or the circles have done meanwhile.
    pub asked: Option<u16>,
}

impl Screen {
    pub fn show(&mut self) {
        self.open = true;
        self.focus = Focus::Grid;
        self.adding = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.adding = None;
    }

    /// Move the cursor `dx` circles across or `dy` rows down, over `count`
    /// circles and the add circle after them. Down from the bottom row
    /// goes onto the mixer strip, and up from there comes back.
    pub fn step(&mut self, dx: i32, dy: i32, count: usize) {
        let cells = count + 1;
        let cols = self.cols.max(1);
        if dy < 0 && self.focus == Focus::Mixer {
            self.focus = Focus::Grid;
        } else if dy > 0 && self.focus == Focus::Grid {
            if self.cursor + cols < cells {
                self.cursor += cols;
            } else if self.cursor / cols == (cells - 1) / cols {
                self.focus = Focus::Mixer;
            } else {
                // The short last row, from the end of the one above.
                self.cursor = cells - 1;
            }
        } else if dy < 0 {
            if self.cursor >= cols {
                self.cursor -= cols;
            }
        } else if self.focus == Focus::Grid {
            self.cursor = self.cursor.saturating_add_signed(dx as isize).min(cells - 1);
        }
        self.keep_in_view(count);
    }

    /// The cursor kept on a circle that exists and its row on the screen.
    pub fn keep_in_view(&mut self, count: usize) {
        self.cursor = self.cursor.min(count);
        let cols = self.cols.max(1);
        let rows = self.rows.max(1);
        let row = self.cursor / cols;
        if row < self.scroll {
            self.scroll = row;
        } else if row >= self.scroll + rows {
            self.scroll = row + 1 - rows;
        }
        let last_row = count / cols;
        self.scroll = self.scroll.min(last_row.saturating_sub(rows - 1));
    }

    /// The add list's cursor moved `delta` rows, held to its rows.
    pub fn step_add(&mut self, delta: i32) {
        if let Some((rows, at)) = self.adding.as_mut() {
            *at = at.saturating_add_signed(delta as isize).min(rows.len().saturating_sub(1));
        }
    }
}
