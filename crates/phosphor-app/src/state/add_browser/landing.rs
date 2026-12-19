//! Where a new track lands: right after the selected one, the way Live,
//! Logic and Bitwig add a track.
//!
//! * After a track inside a group, inside that group, right after it.
//! * On a group's own row, as the group's last track — unfolded, so the
//!   track is seen arriving.
//! * On a bus or the master, or on nothing, before the buses, as before.
//!
//! The buses stay last whatever happens: they are furniture, not tracks.

use crate::state::{NavState, TrackState};

/// A new track's place, worked out before it exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    /// The row it takes, counted in the list as it is now.
    pub at: usize,
    /// The group it plays into, by the group's mixer id.
    pub group: Option<usize>,
    /// A folded group's row, to unfold so the new track shows.
    pub unfold: Option<usize>,
}

impl NavState {
    /// Where a track added now would go — see the module notes.
    #[must_use]
    pub fn new_track_landing(&self) -> Landing {
        let buses = self.tracks.iter().position(TrackState::is_bus).unwrap_or(self.tracks.len());
        let before_buses = Landing { at: buses, group: None, unfold: None };
        let cursor = self.track_cursor;
        let Some(track) = self.tracks.get(cursor).filter(|t| !t.is_bus()) else {
            return before_buses;
        };
        if track.is_group() {
            let members = self.group_members(cursor);
            return Landing {
                at: members.end.min(buses),
                group: track.mixer_id,
                unfold: track.folded.then_some(cursor),
            };
        }
        // A track in a group joins it — when the group is really there.
        let group = track.group.filter(|_| self.group_row(cursor).is_some_and(|g| g != cursor));
        Landing { at: (cursor + 1).min(buses), group, unfold: None }
    }

    /// The track the add has just put in at row `from` (before the buses)
    /// moved to its landing, joined to its group, the group unfolded, and
    /// the cursor and the instrument panel on it. Answers the row it is on.
    pub fn land_new_track(&mut self, from: usize, landing: Landing) -> usize {
        let to = landing.at.min(from);
        if to != from && from < self.tracks.len() {
            let track = self.tracks.remove(from);
            self.tracks.insert(to, track);
        }
        if let Some(track) = self.tracks.get_mut(to) {
            track.group = landing.group;
            track.color_index = TrackState::colour_at(to);
        }
        if let Some(row) = landing.unfold {
            if let Some(group) = self.tracks.get_mut(row) {
                group.folded = false;
            }
        }
        self.track_cursor = to;
        self.keep_cursor_in_view();
        self.show_current_track_controls();
        to
    }
}

#[cfg(test)]
mod tests {
    use crate::state::{initial_tracks, NavState, TrackState};
    use phosphor_core::project::TrackKind;

    fn track(name: &str, id: usize) -> TrackState {
        let mut t = TrackState::new(name, 0, false, TrackKind::Instrument, Vec::new());
        t.mixer_id = Some(id);
        t
    }

    /// Two tracks, a group holding two more, then the buses.
    fn song() -> NavState {
        let mut nav = NavState::new(initial_tracks());
        let mut group = TrackState::new("group 1", 0, false, TrackKind::Group, Vec::new());
        group.mixer_id = Some(50);
        let mut rows = vec![track("a", 1), track("b", 2), group, track("c", 3), track("d", 4)];
        rows[3].group = Some(50);
        rows[4].group = Some(50);
        for (i, row) in rows.into_iter().enumerate() {
            nav.tracks.insert(i, row);
        }
        nav
    }

    #[test]
    fn after_the_cursor_and_into_its_group() {
        let mut nav = song();
        nav.track_cursor = 0;
        assert_eq!(nav.new_track_landing().at, 1);
        assert_eq!(nav.new_track_landing().group, None);
        // A member: right after it, inside.
        nav.track_cursor = 3;
        let l = nav.new_track_landing();
        assert_eq!((l.at, l.group), (4, Some(50)));
        // The group row: its last track, unfolded.
        nav.track_cursor = 2;
        nav.tracks[2].folded = true;
        let l = nav.new_track_landing();
        assert_eq!((l.at, l.group, l.unfold), (5, Some(50), Some(2)));
        // A bus: before the buses.
        nav.track_cursor = nav.tracks.iter().position(TrackState::is_bus).unwrap();
        assert_eq!(nav.new_track_landing().at, 5);
    }

    #[test]
    fn landing_moves_the_track_and_joins_the_group() {
        let mut nav = song();
        nav.track_cursor = 3;
        let landing = nav.new_track_landing();
        nav.tracks.insert(5, track("new", 9));
        let at = nav.land_new_track(5, landing);
        assert_eq!(at, 4);
        assert_eq!(nav.tracks[4].name, "new");
        assert_eq!(nav.tracks[4].group, Some(50));
        assert_eq!(nav.track_cursor, 4);
        assert_eq!(nav.group_members(2), 3..6, "the group lost its run");
    }
}
