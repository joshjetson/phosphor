//! App methods: groups — summing folders in the tracks pane.
//!
//! Shift+J/K widens a selection of tracks, `g` gathers it into a group
//! above it, `G` takes the group away (its tracks stay, playing to the
//! master again), `f` folds the group's tracks out of sight and back. The
//! list edits are `phosphor_app::state::groups`'; this file is the glue:
//! the keys, the live strip and its engine commands, the undo step.

use super::*;
use crate::state::undo::StateSlice;
use crate::state::TrackState;

impl App {
    /// A tracks-pane key that is the groups': Shift+J/K, `g`, `G`, `f`.
    /// Returns whether it was.
    pub(crate) fn handle_group_key(&mut self, key: crossterm::event::KeyEvent) -> bool {
        // Shift and ↑/↓ widen the selection too, as in every DAW's list.
        match capital(key, Arrows::UpDown).code {
            KeyCode::Char('J') => self.nav.extend_track_selection(true),
            KeyCode::Char('K') => self.nav.extend_track_selection(false),
            KeyCode::Char('g') => self.group_selection(),
            KeyCode::Char('G') => self.ask_ungroup(),
            KeyCode::Char('f') => self.toggle_fold(),
            _ => return false,
        }
        true
    }

    /// `g`, and Group in the add browser's Tracks: the selected tracks — or
    /// the one under the cursor — into a new group above them. One undo
    /// step.
    pub(crate) fn group_selection(&mut self) {
        let rows = self.nav.track_selection();
        if let Err(why) = self.nav.check_groupable(rows) {
            return self.flash(why);
        }
        let name = self.nav.next_group_name();
        let mut strip = TrackState::new(&name, rows.0 % 8, false, TrackKind::Group, Vec::new());
        // At unity, so grouping changes nothing until the fader moves: the
        // couple of decibels down a new track starts at is a rule about
        // sources, and a group is not one (the buses start at unity too).
        strip.volume = 1.0;
        let held = rows.1 - rows.0 + 1;
        self.build_group(strip, rows);
        self.nav.push_undo_step(
            StateSlice::TrackGroup { at: rows.0, strip: None, held },
            StateSlice::TrackGroup { at: rows.0, strip: self.nav.tracks.get(rows.0).map(|t| Box::new(t.with_plugins_read())), held },
            "group",
        );
        self.flash(format!(
            "{name} \u{00b7} {held} track{} play through it \u{00b7} f folds \u{00b7} G ungroups",
            if held == 1 { "" } else { "s" },
        ));
    }

    /// A live group from `strip` — a fresh mixer identity, the strip told
    /// to the engine — put in above `rows`, which then play into it.
    pub(crate) fn build_group(&mut self, mut strip: TrackState, rows: (usize, usize)) {
        let id = self.next_track_id;
        self.next_track_id += 1;
        strip.mixer_id = Some(id);
        strip.group = None;
        let handle = Arc::new(TrackHandle::new(id, TrackKind::Group));
        strip.handle = Some(handle);
        strip.sync_to_audio();
        let built = self.send_built(|out| engine_build::group(&strip, out));
        self.nav.insert_group(rows, strip);
        self.adopt_chain(rows.0, built);
        let members: Vec<usize> = self.nav.group_members(rows.0).filter_map(|i| self.nav.tracks[i].mixer_id).collect();
        for track_id in members {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetGroup { track_id, group: Some(id) });
        }
    }

    /// `G`: ask before taking away the group under the cursor (or the one
    /// the cursor's track is in) when it has inserts — they go with it.
    fn ask_ungroup(&mut self) {
        let Some(at) = self.nav.group_row(self.nav.track_cursor) else {
            return self.flash("not in a group \u{00b7} g groups tracks");
        };
        if self.nav.tracks[at].fx_chain.is_empty() {
            return self.ungroup_here();
        }
        let question = format!("Ungroup {} and drop its effects?  y/n", self.nav.tracks[at].name);
        self.nav.track_cursor = at;
        self.nav.confirm_modal.show(ConfirmKind::Ungroup, &question);
    }

    /// Take the group away: its tracks stay, playing to the master. One
    /// undo step, which puts the group back as it was.
    pub(crate) fn ungroup_here(&mut self) {
        let Some(at) = self.nav.group_row(self.nav.track_cursor) else { return };
        let held = self.nav.group_members(at).len();
        // The group's own lanes go with it: a write on them finished first.
        self.nav.end_writes_on_tracks(&[at]);
        // Its plugin inserts' state read back first: the group undo brings
        // back must sound as this one does.
        let before = StateSlice::TrackGroup { at, strip: self.nav.tracks.get(at).map(|t| Box::new(t.with_plugins_read())), held };
        let Some(name) = self.dissolve_group(at) else { return };
        self.nav.push_undo_step(before, StateSlice::TrackGroup { at, strip: None, held }, "ungroup");
        self.flash(format!("{name} ungrouped \u{00b7} u brings it back"));
    }

    /// The group at row `at` out of the list and the engine, its tracks
    /// back on the master. Returns its name.
    pub(crate) fn dissolve_group(&mut self, at: usize) -> Option<String> {
        let members: Vec<usize> = self.nav.group_members(at).filter_map(|i| self.nav.tracks[i].mixer_id).collect();
        let (group, _) = self.nav.remove_group(at)?;
        let tx = &self.engine.shared.mixer_command_tx;
        for track_id in members {
            let _ = tx.send(MixerCommand::SetGroup { track_id, group: None });
        }
        if let Some(track_id) = group.mixer_id {
            let _ = tx.send(MixerCommand::RemoveTrack { track_id });
        }
        self.nav.track_selected = false;
        Some(group.name)
    }

    /// Undo and redo of `g` and `G`: the group at `at` made to be there or
    /// not, holding the `held` rows under it.
    pub(crate) fn apply_group_slice(&mut self, at: usize, strip: Option<&TrackState>, held: usize) {
        let here = self.nav.tracks.get(at).is_some_and(TrackState::is_group);
        match (strip, here) {
            (Some(strip), false) if held > 0 => self.build_group(strip.clone(), (at, at + held - 1)),
            (None, true) => {
                self.dissolve_group(at);
            }
            _ => {}
        }
    }

    /// `f`: fold the group's tracks under it, or unfold them. The cursor
    /// goes to the group when its tracks fold away under it. A view, like
    /// the lanes' zoom: kept with the song, not an undo step.
    fn toggle_fold(&mut self) {
        let Some(at) = self.nav.group_row(self.nav.track_cursor) else {
            return self.flash("not in a group \u{00b7} g groups tracks, f folds them");
        };
        let group = &mut self.nav.tracks[at];
        group.folded = !group.folded;
        let words = if group.folded { "folded" } else { "unfolded" };
        let name = group.name.clone();
        if self.nav.tracks[at].folded {
            self.nav.track_cursor = at;
        }
        self.nav.track_anchor = None;
        self.nav.keep_cursor_in_view();
        self.flash(format!("{name} {words} \u{00b7} f again"));
    }
}
