//! Groups: summing folders in the track list.
//!
//! A group is a strip of its own — fader, mute, solo, pan, sends, inserts —
//! sitting directly above the tracks it holds, which play into it instead
//! of the master (the engine's half is `phosphor_core::mixer::groups`). Its
//! tracks name it by its mixer id, the way a sidechain key names its
//! source, and they are always the rows right under it: `g` groups a run of
//! neighbouring tracks, the way Logic's track stacks and Ableton's group
//! tracks gather a selection. One level: a group never holds a group.
//!
//! Folding hides a group's tracks under it. The rows the pane shows are
//! worked out here, once per frame, so the cursor and the scroll walk shown
//! rows and never land on a hidden one.
//!
//! UI-free: the front end owns the keys, the undo step and the engine.

use super::{NavState, TrackState};
use phosphor_core::project::TrackKind;

/// The group row row `index` of `tracks` belongs to: itself when it is a
/// group, its group when it is in one.
#[must_use]
pub fn group_row(tracks: &[TrackState], index: usize) -> Option<usize> {
    let track = tracks.get(index)?;
    if track.is_group() {
        return Some(index);
    }
    let id = track.group?;
    (0..index).rev().find(|&i| tracks[i].is_group() && tracks[i].mixer_id == Some(id))
}

/// Whether solo leaves row `index` of `tracks` audible: soloed itself, in
/// a soloed group, or a group with a soloed track — the engine's rule
/// (`phosphor_core::mixer::groups`).
#[must_use]
pub fn heard_under_solo(tracks: &[TrackState], index: usize) -> bool {
    let track = &tracks[index];
    if track.soloed {
        return true;
    }
    if track.is_group() {
        let id = track.mixer_id;
        return tracks[index + 1..].iter().take_while(|t| id.is_some() && t.group == id).any(|t| t.soloed);
    }
    group_row(tracks, index).is_some_and(|g| tracks[g].soloed)
}

/// Whether row `index` of `tracks` is heard in the mix: neither it nor its
/// group muted, and solo — anywhere in the song — leaving it audible. What
/// the engine plays and so what a MIDI export holds.
#[must_use]
pub fn heard(tracks: &[TrackState], index: usize) -> bool {
    let any_solo = tracks.iter().any(|t| !t.is_bus() && t.soloed);
    let group_muted = group_row(tracks, index).is_some_and(|g| tracks[g].muted);
    !tracks[index].muted && !group_muted && (!any_solo || heard_under_solo(tracks, index))
}

impl NavState {
    /// The rows of the track list `g` would group: from where Shift+J/K
    /// began to the cursor, or the cursor's row alone.
    #[must_use]
    pub fn track_selection(&self) -> (usize, usize) {
        let anchor = self.track_anchor.unwrap_or(self.track_cursor);
        (anchor.min(self.track_cursor), anchor.max(self.track_cursor))
    }

    /// Shift+J/K: the selection one row further down or up, from wherever
    /// it began. Over shown rows only, and only over tracks a group can
    /// hold.
    pub fn extend_track_selection(&mut self, down: bool) {
        let anchor = self.track_anchor.unwrap_or(self.track_cursor);
        let next = if down { self.next_shown(self.track_cursor) } else { self.prev_shown(self.track_cursor) };
        if let Some(next) = next.filter(|&i| groupable(&self.tracks[i])) {
            self.track_anchor = Some(anchor);
            self.track_cursor = next;
            self.keep_cursor_in_view();
        }
    }

    /// Why the selection cannot be grouped, if it cannot.
    pub fn check_groupable(&self, (first, last): (usize, usize)) -> Result<(), &'static str> {
        let rows = self.tracks.get(first..=last).ok_or("no tracks here")?;
        if rows.iter().any(TrackState::is_group) {
            return Err("a group cannot hold a group \u{00b7} G ungroups it first");
        }
        if rows.iter().any(|t| t.group.is_some()) {
            return Err("already in a group \u{00b7} G takes it out");
        }
        if !rows.iter().all(groupable) {
            return Err("buses and the master can't be grouped");
        }
        // A group is a strip in the engine: past the room the engine made
        // for strips, adding one would grow its list on the audio thread.
        let strips = self.tracks.iter().filter(|t| t.mixer_id.is_some() && !t.is_bus()).count();
        if strips >= phosphor_core::mixer::TRACK_CAPACITY {
            return Err("no room for another strip \u{00b7} delete or ungroup one");
        }
        Ok(())
    }

    /// A group put in above `first..=last`, holding them. The new strip is
    /// the caller's — built with its mixer id and handle — and goes in at
    /// `first`; the tracks under it then name it.
    pub fn insert_group(&mut self, (first, last): (usize, usize), group: TrackState) {
        let id = group.mixer_id;
        self.tracks.insert(first, group);
        for track in &mut self.tracks[first + 1..=last + 1] {
            track.group = id;
        }
        self.track_anchor = None;
        self.track_cursor = first;
        self.keep_cursor_in_view();
    }

    /// The group at `index` taken out, its tracks playing to the master
    /// again. Returns the strip and how many tracks it held.
    pub fn remove_group(&mut self, index: usize) -> Option<(TrackState, usize)> {
        if !self.tracks.get(index).is_some_and(TrackState::is_group) {
            return None;
        }
        let held = self.group_members(index).len();
        let group = self.tracks.remove(index);
        for track in self.tracks.iter_mut().filter(|t| t.group.is_some() && t.group == group.mixer_id) {
            track.group = None;
        }
        self.track_cursor = index.min(self.tracks.len().saturating_sub(1));
        self.keep_cursor_in_view();
        Some((group, held))
    }

    /// A track brought back by undo may name a group that is gone — one
    /// ungrouped and grouped again since, under a new identity. It joins
    /// the group it now sits in (the row above it is that group, or one of
    /// its tracks), or plays to the master.
    pub fn repair_group(&mut self, index: usize) {
        let Some(id) = self.tracks.get(index).and_then(|t| t.group) else { return };
        if self.tracks.iter().any(|t| t.is_group() && t.mixer_id == Some(id)) {
            return;
        }
        let above = index.checked_sub(1).and_then(|i| self.tracks.get(i));
        let joins = above.and_then(|t| if t.is_group() { t.mixer_id } else { t.group });
        self.tracks[index].group = joins;
    }

    /// The group row a row belongs to: itself when it is a group, its
    /// group when it is in one.
    #[must_use]
    pub fn group_row(&self, index: usize) -> Option<usize> {
        group_row(&self.tracks, index)
    }

    /// The rows of the tracks the group at `index` holds — always the rows
    /// right under it.
    #[must_use]
    pub fn group_members(&self, index: usize) -> std::ops::Range<usize> {
        let id = self.tracks.get(index).filter(|t| t.is_group()).and_then(|t| t.mixer_id);
        let held = self.tracks[index + 1..].iter().take_while(|t| id.is_some() && t.group == id).count();
        index + 1..index + 1 + held
    }

    /// A name for a new group: "group 1", "group 2"…
    #[must_use]
    pub fn next_group_name(&self) -> String {
        let n = (1..).find(|n| !self.tracks.iter().any(|t| t.is_group() && t.name == format!("group {n}")));
        format!("group {}", n.unwrap_or(1))
    }

    /// [`heard_under_solo`] for this song's rows, for the pane's dimming.
    #[must_use]
    pub fn heard_under_solo(&self, index: usize) -> bool {
        heard_under_solo(&self.tracks, index)
    }

    /// Whether the row is inside the Shift+J/K selection.
    #[must_use]
    pub fn in_track_selection(&self, index: usize) -> bool {
        let (first, last) = self.track_selection();
        self.track_anchor.is_some() && (first..=last).contains(&index)
    }

    // ── What the pane shows ──

    /// Whether the row is hidden in a folded group.
    #[must_use]
    pub fn is_folded_away(&self, index: usize) -> bool {
        self.tracks[index].group.is_some()
            && self.group_row(index).is_some_and(|g| g != index && self.tracks[g].folded)
    }

    /// The rows the pane shows from its scroll position down, at most a
    /// pane's worth — what is drawn, and what the cursor walks. A pane's
    /// worth of indices, walked once a frame over a list of a few dozen
    /// tracks at most.
    #[must_use]
    pub fn shown_rows(&self) -> Vec<usize> {
        self.shown_from(self.track_scroll).take(self.track_rows.max(1)).collect()
    }

    /// Shown rows from `start` down. A folded group's rows are skipped by
    /// remembering the last group passed: its tracks always follow it.
    fn shown_from(&self, start: usize) -> impl Iterator<Item = usize> + '_ {
        let mut folded: Option<Option<usize>> = None;
        // Starting inside a folded group still hides its rows.
        if let Some(g) = start.checked_sub(1).and_then(|before| self.group_row(before)) {
            if self.tracks[g].folded {
                folded = Some(self.tracks[g].mixer_id);
            }
        }
        (start..self.tracks.len()).filter(move |&i| {
            let track = &self.tracks[i];
            if track.is_group() {
                folded = track.folded.then_some(track.mixer_id);
                return true;
            }
            !(track.group.is_some() && folded == Some(track.group))
        })
    }

    /// Every row the pane shows, top to bottom — a folded group's tracks
    /// left out. What a controller's track buttons walk.
    #[must_use]
    pub fn shown_tracks(&self) -> Vec<usize> {
        self.shown_from(0).collect()
    }

    /// The next shown row after `index`.
    #[must_use]
    pub fn next_shown(&self, index: usize) -> Option<usize> {
        (index + 1..self.tracks.len()).find(|&i| !self.is_folded_away(i))
    }

    /// The shown row before `index`.
    #[must_use]
    pub fn prev_shown(&self, index: usize) -> Option<usize> {
        (0..index).rev().find(|&i| !self.is_folded_away(i))
    }

    /// The pane's rows moved on by one shown row, down or up, the cursor
    /// left where it is: a clip held at the pane's edge while it is dragged
    /// to a track out of sight. Answers whether they moved.
    pub fn scroll_rows(&mut self, down: bool) -> bool {
        let next = if down {
            self.more_rows_below().then(|| self.next_shown(self.track_scroll)).flatten()
        } else {
            self.prev_shown(self.track_scroll)
        };
        next.inspect(|&row| self.track_scroll = row).is_some()
    }

    /// Scroll so the cursor's row is among the shown rows.
    pub fn keep_cursor_in_view(&mut self) {
        if self.track_cursor < self.track_scroll {
            self.track_scroll = self.track_cursor;
            return;
        }
        while !self.shown_rows().contains(&self.track_cursor) {
            match self.next_shown(self.track_scroll) {
                Some(next) if next <= self.track_cursor => self.track_scroll = next,
                _ => break,
            }
        }
    }

    /// Whether there are shown rows below the pane.
    #[must_use]
    pub fn more_rows_below(&self) -> bool {
        self.shown_from(self.track_scroll).nth(self.track_rows.max(1)).is_some()
    }
}

/// Whether a track can go in a group: an instrument or audio track.
fn groupable(track: &TrackState) -> bool {
    matches!(track.kind, TrackKind::Instrument | TrackKind::Audio)
}

#[cfg(test)]
mod tests;
