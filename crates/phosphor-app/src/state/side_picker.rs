//! The compressor's sidechain source picker: the list Enter (or a click)
//! opens on the panel's `source` row — no key, every other track, and the
//! pads of the tracks that have them — with a cursor to choose one by.
//!
//! The list is made once, when it opens, from [`crate::sidechain::choices`]:
//! the same list `h`/`l` steps through, so the two can never disagree.

use crate::sidechain::Choice;

/// The picker while it is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidePicker {
    /// The strip it chooses a key for, by its place in the track list.
    pub track: usize,
    pub choices: Vec<Choice>,
    pub cursor: usize,
}

impl SidePicker {
    /// The picker for the strip at `track`, its cursor on line `cursor` —
    /// the key the strip runs now.
    #[must_use]
    pub fn new(track: usize, choices: Vec<Choice>, cursor: usize) -> Self {
        let cursor = cursor.min(choices.len().saturating_sub(1));
        Self { track, choices, cursor }
    }

    /// One line down, or up; it stops at either end.
    pub fn step(&mut self, down: bool) {
        self.cursor = if down { (self.cursor + 1).min(self.choices.len().saturating_sub(1)) } else { self.cursor.saturating_sub(1) };
    }

    /// The line the cursor is on.
    #[must_use]
    pub fn current(&self) -> Option<&Choice> {
        self.choices.get(self.cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(label: &str) -> Choice {
        Choice { source: None, label: label.to_string(), pad: false, refused: None }
    }

    /// The cursor walks the list and stops at its ends.
    #[test]
    fn the_cursor_stops_at_the_ends() {
        let mut picker = SidePicker::new(0, vec![line("off"), line("Drums")], 5);
        assert_eq!(picker.cursor, 1, "a cursor past the end starts on the last line");
        picker.step(true);
        assert_eq!(picker.cursor, 1);
        picker.step(false);
        picker.step(false);
        assert_eq!(picker.current().map(|c| c.label.as_str()), Some("off"));
    }
}
