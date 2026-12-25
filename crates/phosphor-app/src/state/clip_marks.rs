//! Several clips selected at once.
//!
//! The clip under the tracks pane's cursor is always selected; the marks
//! are the others — added by Ctrl+click, by a box drawn on the lanes, by
//! H and L widening from the cursor — so that y, d, Space+D, Ctrl+X, a
//! drag and the held keys act on them all at once, as a rubber band
//! selection does in every arranger.
//!
//! A mark names a clip by its track's identity (its mixer id) and its
//! start, not by row and place in the list: clips never share a start on
//! one track, a start survives the renumbering a cut or a paste elsewhere
//! on the track brings, and an id survives tracks added, deleted or
//! grouped above it, where an index would come to name another clip. A
//! mark whose clip has gone names nothing and is passed over. Where the
//! player is looking, not part of the song: never saved, never on the
//! undo stack.

use super::{NavState, TrackElement};

impl NavState {
    /// The clip under the cursor, when the cursor is on one.
    #[must_use]
    pub fn cursor_clip(&self) -> Option<(usize, usize)> {
        match self.track_element {
            TrackElement::Clip(c) if self.track_selected => {
                let track = self.track_cursor;
                (c < self.tracks.get(track)?.clips.len()).then_some((track, c))
            }
            _ => None,
        }
    }

    /// Every selected clip — the cursor's and the marked ones — in track
    /// order and song order within a track, each once.
    #[must_use]
    pub fn selected_clips(&self) -> Vec<(usize, usize)> {
        let mut all: Vec<(usize, usize)> = self.clip_marks.iter().filter_map(|&mark| self.named_clip(mark)).collect();
        all.extend(self.cursor_clip());
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether more than the cursor's clip is selected.
    #[must_use]
    pub fn several_selected(&self) -> bool {
        // Asked by the hint bar every frame. No marks is the usual answer
        // and costs nothing; with marks it is a walk of the track list for
        // each — a handful of comparisons a frame, never on the audio
        // thread — so it is not worth a cache to keep in step.
        !self.clip_marks.is_empty() && self.selected_clips().len() > 1
    }

    /// Whether clip `clip_idx` on track `track_idx` is marked. Asked once
    /// for each clip drawn: a look through the few marks there are.
    #[must_use]
    pub fn is_marked(&self, track_idx: usize, clip_idx: usize) -> bool {
        !self.clip_marks.is_empty() && self.clip_name(track_idx, clip_idx).is_some_and(|mark| self.clip_marks.contains(&mark))
    }

    /// Mark the clip, or unmark it if it is marked. Answers whether it is
    /// marked now.
    pub fn toggle_mark(&mut self, track_idx: usize, clip_idx: usize) -> bool {
        let Some(mark) = self.clip_name(track_idx, clip_idx) else { return false };
        match self.clip_marks.iter().position(|&m| m == mark) {
            Some(at) => {
                self.clip_marks.remove(at);
                false
            }
            None => {
                self.clip_marks.push(mark);
                true
            }
        }
    }

    /// Mark exactly these clips.
    pub fn mark_clips(&mut self, clips: &[(usize, usize)]) {
        self.clip_marks = clips.iter().filter_map(|&(t, c)| self.clip_name(t, c)).collect();
    }

    /// A clip's name — its track's mixer id and its start — which a mark
    /// keeps, and a drag keeps for the clips it carries: still the same
    /// clip after a take lands, a clip is cut or tracks are added.
    #[must_use]
    pub fn clip_name(&self, track_idx: usize, clip_idx: usize) -> Option<(usize, i64)> {
        let track = self.tracks.get(track_idx)?;
        Some((track.mixer_id?, track.clips.get(clip_idx)?.start_tick))
    }

    /// The clip a name names, if it is still there.
    #[must_use]
    pub fn named_clip(&self, (id, start): (usize, i64)) -> Option<(usize, usize)> {
        let t = self.tracks.iter().position(|t| t.mixer_id == Some(id))?;
        let c = self.tracks[t].clips.iter().position(|c| c.start_tick == start)?;
        Some((t, c))
    }
}
