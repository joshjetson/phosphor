//! The take lanes: a comp's takes, a row each under its track — `e` on a
//! held audio clip with takes to choose from, `-- TAKES --` — and where the
//! keys are among them. Where the player is looking, not part of the song:
//! never saved, never on the undo stack.
//!
//! The comp is found again from a tick inside it, not by its pieces'
//! indices, which every swipe changes: the lanes stay on the comp however
//! it is cut, joined, renumbered or undone, and shut when it has gone.

use super::comp::Comp;
use super::NavState;

/// The take lanes' state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TakeLanes {
    /// The track whose comp shows its takes, by mixer id: `None` shut.
    pub track: Option<usize>,
    /// A tick inside the comp, which finds it again.
    pub anchor: i64,
    /// The take the cursor's row is, by its place in the stack.
    pub row: usize,
    /// The cursor, in song ticks.
    pub cursor: i64,
    /// Where a swipe began (`Enter`), while one runs: `-- SWIPE --`.
    pub swipe: Option<i64>,
    /// The take heard alone (`s`), while it is: the engine plays it over
    /// the whole comp, the comp itself untouched.
    pub hear: Option<usize>,
    /// The undo stack's state when the hearing began: the song changed
    /// since — an edit, an undo, a take landing — ends it, the engine
    /// given the song's clips again.
    pub heard_at: u64,
    /// The take row the pane starts at when the track's own row has gone
    /// off above — the scroll, as the automation lane keeps its own.
    pub scroll: Option<usize>,
}

impl TakeLanes {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.track.is_some()
    }

    /// The stretch a running swipe covers: from where it began to the
    /// cursor, whichever way it went.
    #[must_use]
    pub fn swiped(&self) -> Option<(i64, i64)> {
        let from = self.swipe?;
        Some((from.min(self.cursor), from.max(self.cursor)))
    }
}

impl NavState {
    /// The comp track `index` shows takes for, while the lanes are open on
    /// it and it still has takes to choose from.
    #[must_use]
    pub fn take_comp(&self, index: usize) -> Option<Comp> {
        let clips = &self.tracks.get(index)?.clips;
        Comp::of(clips, self.take_piece(index)?, &self.tempo).filter(|c| c.has_choice(clips))
    }

    /// The piece of that comp the anchor is in — any piece finds the comp —
    /// while the lanes are open on track `index`.
    #[must_use]
    pub fn take_piece(&self, index: usize) -> Option<usize> {
        let track = self.tracks.get(index)?;
        if track.mixer_id.is_none() || self.take_lanes.track != track.mixer_id {
            return None;
        }
        let at = self.take_lanes.anchor;
        track.clips.iter().position(|c| c.audio.is_some() && c.covers(at))
    }

    /// How many takes track `index` shows rows for: none while shut.
    #[must_use]
    pub fn take_rows(&self, index: usize) -> usize {
        self.take_comp(index).map_or(0, |c| c.takes(&self.tracks[index].clips).len())
    }

    /// Open the lanes on the comp clip `clip` of the cursor's track is a
    /// piece of, the cursor on the take that plays there. Answers whether
    /// there were takes to show.
    pub fn open_take_lanes(&mut self, clip: usize) -> bool {
        let Some(track) = self.tracks.get(self.track_cursor) else { return false };
        let Some(c) = track.clips.get(clip) else { return false };
        if !Comp::of(&track.clips, clip, &self.tempo).is_some_and(|k| k.has_choice(&track.clips)) {
            return false;
        }
        let row = c.audio.as_ref().map_or(0, |a| a.active);
        let start = c.start_tick;
        self.take_lanes = TakeLanes { track: track.mixer_id, anchor: start, row, cursor: start, ..TakeLanes::default() };
        true
    }

    /// Shut the lanes.
    pub fn close_take_lanes(&mut self) {
        self.take_lanes = TakeLanes::default();
    }
}
