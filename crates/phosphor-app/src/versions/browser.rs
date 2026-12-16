//! The list behind Space+U: the open song's versions, newest first.

use super::Version;
use crate::wall_clock::Local;

/// The versions list, while it is up.
#[derive(Debug, Default)]
pub struct Browser {
    pub open: bool,
    /// The song's name, for the header.
    pub song: String,
    /// Newest first.
    pub rows: Vec<Version>,
    pub cursor: usize,
    /// When the list was read, for "today" and "yesterday".
    pub now: Local,
}

impl Browser {
    /// Open on `rows`, the cursor on the newest.
    pub fn show(&mut self, song: String, rows: Vec<Version>, now: Local) {
        *self = Self { open: true, song, rows, cursor: 0, now };
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn move_cursor(&mut self, delta: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// The version under the cursor.
    #[must_use]
    pub fn selected(&self) -> Option<&Version> {
        self.rows.get(self.cursor)
    }

    /// `versions of neon_causeway · 23 kept · 4.1 MB`.
    #[must_use]
    pub fn header(&self) -> String {
        let bytes = self.rows.iter().map(|v| v.bytes).sum();
        format!("versions of {} \u{00b7} {} kept \u{00b7} {}", self.song, self.rows.len(), super::size_words(bytes))
    }
}
