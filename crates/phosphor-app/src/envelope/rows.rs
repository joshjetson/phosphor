//! The tracks pane's rows with automation shown: each track's own row,
//! and under every track that takes lanes, its lane row — one row height,
//! so the pane scrolls and fits rows as it always did. With the view shut
//! the rows are the tracks', exactly as before. A comp's take lanes, while
//! they are open, are rows too, between the track's own row and its lane:
//! one per take, the newest on top (see [`crate::state::take_lanes`]).
//!
//! The scroll is the track at the top and, when that track's own row has
//! gone off above, the mark that its lane — or one of its take rows — is
//! the first row; the cursor is the track under it and, on a lane, the
//! mark that it is on that track's lane. Both marks name the track by its
//! mixer id, so nothing else that moves the cursor or the scroll can leave
//! one pointing at another track.

use crate::state::NavState;

/// One row of the tracks pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneRow {
    /// A track's own row, by its index.
    Track(usize),
    /// A take of the comp a track shows takes for: the track's index and
    /// the take's place in the stack.
    Take(usize, usize),
    /// The lane row under a track, by the track's index.
    Lane(usize),
}

impl PaneRow {
    /// The track the row belongs to.
    #[must_use]
    pub fn track(self) -> usize {
        match self {
            Self::Track(i) | Self::Take(i, _) | Self::Lane(i) => i,
        }
    }
}

impl NavState {
    /// Whether track `index` shows a lane row: the view is open and the
    /// track takes lanes.
    #[must_use]
    pub fn shows_lane(&self, index: usize) -> bool {
        self.automation.open && self.tracks.get(index).is_some_and(super::takes_lanes)
    }

    /// Whether track `index` is the one `mark` names, by its mixer id.
    fn names_track(&self, index: usize, mark: Option<usize>) -> bool {
        mark.is_some() && self.tracks.get(index).and_then(|t| t.mixer_id) == mark
    }

    /// Whether the cursor is on its track's lane row.
    #[must_use]
    pub fn cursor_on_lane(&self) -> bool {
        self.shows_lane(self.track_cursor) && self.names_track(self.track_cursor, self.automation.lane_row)
    }

    /// Whether a lane has the keys: the cursor on it, Enter pressed (or a
    /// click), the tracks pane focused — `-- AUTOMATION --`.
    #[must_use]
    pub fn lane_has_keys(&self) -> bool {
        self.automation.editing && self.focused_pane == crate::state::Pane::Tracks && self.cursor_on_lane()
    }

    /// Put the cursor on its track's lane row, or on its own row.
    pub fn set_cursor_on_lane(&mut self, on: bool) {
        self.automation.lane_row = on.then(|| self.tracks.get(self.track_cursor).and_then(|t| t.mixer_id)).flatten();
        if !on {
            self.automation.editing = false;
            self.automation.held = None;
        }
    }

    /// The row the cursor is on: a take row while the take lanes have it.
    #[must_use]
    pub fn cursor_row(&self) -> PaneRow {
        let i = self.track_cursor;
        if self.take_lanes.row < self.take_rows(i) {
            PaneRow::Take(i, self.take_lanes.row)
        } else if self.cursor_on_lane() {
            PaneRow::Lane(i)
        } else {
            PaneRow::Track(i)
        }
    }

    /// Track `index`'s rows, top to bottom: its own, its take rows (the
    /// newest take first) and its lane row, each while it shows.
    fn rows_of(&self, index: usize) -> Vec<PaneRow> {
        let mut rows = vec![PaneRow::Track(index)];
        rows.extend((0..self.take_rows(index)).rev().map(|k| PaneRow::Take(index, k)));
        if self.shows_lane(index) {
            rows.push(PaneRow::Lane(index));
        }
        rows
    }

    /// The first row the pane shows.
    fn scroll_row(&self) -> PaneRow {
        let i = self.track_scroll;
        if let Some(k) = self.take_lanes.scroll.filter(|&k| k < self.take_rows(i)) {
            return PaneRow::Take(i, k);
        }
        let lane = self.shows_lane(i) && self.names_track(i, self.automation.scroll_lane);
        if lane { PaneRow::Lane(i) } else { PaneRow::Track(i) }
    }

    /// Every row from `first` down: the shown tracks', each with its take
    /// and lane rows under it while it shows them.
    fn rows_from(&self, first: PaneRow) -> impl Iterator<Item = PaneRow> + '_ {
        self.shown_from(first.track()).flat_map(move |i| self.rows_of(i)).skip_while(move |&row| row != first)
    }

    /// The rows the pane shows, top to bottom, at most a pane's worth —
    /// what is drawn and what a click finds. A pane's worth of rows, walked
    /// once a frame over a few dozen tracks at most.
    #[must_use]
    pub fn pane_rows(&self) -> Vec<PaneRow> {
        self.rows_from(self.scroll_row()).take(self.track_rows.max(1)).collect()
    }

    /// Whether there are rows below the pane.
    #[must_use]
    pub fn more_rows_below(&self) -> bool {
        self.rows_from(self.scroll_row()).nth(self.track_rows.max(1)).is_some()
    }

    /// Whether there are rows above the pane.
    #[must_use]
    pub fn can_scroll_up(&self) -> bool {
        self.track_scroll > 0 || self.scroll_row() != PaneRow::Track(self.track_scroll)
    }

    /// The pane's rows moved on by one, down or up, the cursor left where
    /// it is. Answers whether they moved.
    pub fn scroll_rows(&mut self, down: bool) -> bool {
        let at = self.scroll_row();
        let next = if down {
            if !self.more_rows_below() {
                return false;
            }
            self.rows_from(at).nth(1)
        } else {
            self.row_above(at)
        };
        match next {
            Some(row) => {
                self.scroll_to(row);
                true
            }
            None => false,
        }
    }

    /// The row above `row`: the one before it among its track's rows, or
    /// the last row of the shown track before.
    fn row_above(&self, row: PaneRow) -> Option<PaneRow> {
        let rows = self.rows_of(row.track());
        match rows.iter().position(|&r| r == row) {
            Some(at) if at > 0 => Some(rows[at - 1]),
            _ => self.rows_of(self.prev_shown(row.track())?).last().copied(),
        }
    }

    /// Make `row` the pane's first.
    fn scroll_to(&mut self, row: PaneRow) {
        self.track_scroll = row.track();
        self.automation.scroll_lane = match row {
            PaneRow::Lane(i) => self.tracks.get(i).and_then(|t| t.mixer_id),
            PaneRow::Track(_) | PaneRow::Take(..) => None,
        };
        self.take_lanes.scroll = match row {
            PaneRow::Take(_, k) => Some(k),
            PaneRow::Track(_) | PaneRow::Lane(_) => None,
        };
    }

    /// Scroll so the cursor's row is among the shown rows — and no further
    /// down than that needs: a pane with room under its last row shows the
    /// rows above its first instead.
    pub fn keep_cursor_in_view(&mut self) {
        // A cursor on a row a folded group hides — an undo can put it back
        // on one — goes to the row the player can see: its group's.
        if self.track_cursor < self.tracks.len() && self.is_folded_away(self.track_cursor) {
            if let Some(shown) = self.prev_shown(self.track_cursor) {
                self.track_cursor = shown;
            }
        }
        self.follow_cursor_row();
        // Room under the last row — the clip view closed, the lanes put
        // away, tracks deleted — is filled from above, so no track sits
        // scrolled off the top beside an empty pane. A row at a time over
        // a few dozen rows, on a key or a change of room, not per frame.
        while self.pane_rows().len() < self.track_rows.max(1) {
            match self.row_above(self.scroll_row()) {
                Some(up) => self.scroll_to(up),
                None => break,
            }
        }
    }

    /// The scroll moved only as far as it takes to show the cursor's row.
    fn follow_cursor_row(&mut self) {
        let cursor = self.cursor_row();
        let scroll = self.scroll_row();
        // Above the pane: it becomes the first row. On the scroll's own
        // track, above is earlier among that track's rows.
        let place = |rows: &[PaneRow], row: PaneRow| rows.iter().position(|&r| r == row);
        let above = cursor.track() < self.track_scroll || {
            let rows = self.rows_of(self.track_scroll);
            cursor.track() == self.track_scroll && place(&rows, cursor) < place(&rows, scroll)
        };
        if above {
            self.scroll_to(cursor);
            return;
        }
        // Below: a row at a time, never past it.
        for _ in 0..self.tracks.len() * 2 + 2 + self.take_rows(cursor.track()) {
            if self.pane_rows().contains(&cursor) {
                break;
            }
            let at = self.scroll_row();
            let next = self.rows_from(at).nth(1);
            match next {
                Some(next) if next.track() <= cursor.track() => self.scroll_to(next),
                _ => break,
            }
        }
    }
}
