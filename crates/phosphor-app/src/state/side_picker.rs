//! A source picker: the list Enter (or a click) opens on a panel's
//! `source` row, with a cursor to choose one by. The compressor's
//! sidechain lists no key, every other track, and the pads of the tracks
//! that have them; a wingman lists the tracks it can light.
//!
//! The list is made once, when it opens, from the same list `h`/`l` steps
//! through ([`crate::sidechain::choices`], [`crate::wingman::sources`]),
//! so the two can never disagree.

use crate::sidechain::Choice;

/// The picker while it is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidePicker {
    /// The strip it chooses a key for, by its place in the track list.
    pub track: usize,
    pub choices: Vec<Choice>,
    pub cursor: usize,
    /// The MIDI rack slot of the wingman it chooses for, or `None` for the
    /// sidechain's key.
    pub wingman: Option<usize>,
}

impl SidePicker {
    /// The picker for the strip at `track`, its cursor on line `cursor` —
    /// the key the strip runs now.
    #[must_use]
    pub fn new(track: usize, choices: Vec<Choice>, cursor: usize) -> Self {
        let cursor = cursor.min(choices.len().saturating_sub(1));
        Self { track, choices, cursor, wingman: None }
    }

    /// The picker for the wingman in `slot` of the track at `track`: the
    /// tracks it can light, its cursor on the one it lights now.
    #[must_use]
    pub fn for_wingman(nav: &crate::state::NavState, track: usize, slot: usize) -> Self {
        use crate::wingman::sources;
        let tracks = &nav.tracks;
        let current = tracks.get(track).and_then(|t| t.midi_fx.get(slot)).and_then(|s| s.source.as_ref()).map(|s| s.id);
        let choices: Vec<Choice> = sources::choices(tracks, track)
            .filter_map(|i| Some(Choice { source: Some((tracks[i].mixer_id?, None)), label: tracks[i].name.clone(), pad: false, refused: None }))
            .collect();
        let at = choices.iter().position(|c| c.source.map(|(id, _)| id) == current).unwrap_or(0);
        Self { wingman: Some(slot), ..Self::new(track, choices, at) }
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
