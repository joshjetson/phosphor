//! Velocity edits in the piano roll, from every place that makes them.
//!
//! The velocity lane's keys move the highlight's velocities, or the cursor
//! column's; a click or a drag in the lane sets the column under it; `,`
//! `.` `<` and `>` on the note grid ride the highlight or the note under
//! the cursor, as they ride edit mode's notes. All of them are
//! [`App::velocity_edit`] — one clamp, one undo rule, one readout — so a
//! held ride, a drag or a sweep of the pencil is one step of `u`.

use super::*;
use crate::state::undo::UndoGesture;

impl App {
    /// Give the notes at `indices` the velocity `to` makes of each one's
    /// own, and say what they are now. A run of these — a held key, a drag
    /// — folds into one undo step. Answers whether there were notes to set.
    pub(crate) fn velocity_edit(&mut self, indices: &[usize], to: impl Fn(u8) -> i32) -> bool {
        let Some((track_idx, _)) = self.nav.clip_view_target else { return false };
        if indices.is_empty() {
            return false;
        }
        let undo_before = self.checkpoint_viewed_track();
        let touched = self.nav.active_clip_mut().map_or(0, |clip| clip.set_velocities(indices, to));
        if touched == 0 {
            return false;
        }
        self.commit_viewed_track_coalesced(undo_before, "velocity", UndoGesture::Velocity { track_idx });
        self.send_clip_update();
        let words = self.nav.active_clip().map(|clip| clip.velocity_words(indices)).unwrap_or_default();
        self.flash(words);
        true
    }

    /// The notes the velocity lane's keys reach: the highlight, or the
    /// cursor column's.
    fn velocity_lane_targets(&self) -> Vec<usize> {
        let pr = &self.nav.clip_view.piano_roll;
        self.nav.active_clip().map_or_else(Vec::new, |clip| pr.velocity_targets(clip))
    }

    /// k or j in the velocity lane.
    pub(crate) fn velocity_lane_nudge(&mut self, delta: i32) {
        let targets = self.velocity_lane_targets();
        if !self.velocity_edit(&targets, |v| i32::from(v) + delta) {
            self.flash("no notes in this column \u{00b7} h/l to one");
        }
    }

    /// A click or a drag in the velocity lane: the notes starting in
    /// column `col` — the highlighted ones among them, while notes are
    /// highlighted — set to `value`.
    pub(crate) fn velocity_column_set(&mut self, col: usize, value: u8) {
        let pr = &self.nav.clip_view.piano_roll;
        let targets = self.nav.active_clip().map_or_else(Vec::new, |clip| pr.velocity_column(clip, col));
        self.velocity_edit(&targets, |_| i32::from(value));
    }

    /// `d` in the velocity lane: the notes back to the velocity a drawn
    /// note gets. Deletes nothing, so it asks nothing; `u` takes it back.
    pub(crate) fn velocity_reset(&mut self) {
        let targets = self.velocity_lane_targets();
        let default = i32::from(self.nav.clip_view.piano_roll.default_velocity);
        if !self.velocity_edit(&targets, |_| default) {
            self.flash("no notes in this column \u{00b7} h/l to one");
        }
    }

    /// `r` in the velocity lane: a straight line of velocity across the
    /// highlight, from its first note's to its last's — a crescendo or a
    /// fade. One undo step.
    pub(crate) fn velocity_ramp(&mut self) {
        let pr = &self.nav.clip_view.piano_roll;
        let targets = match self.nav.active_clip() {
            Some(clip) if pr.has_highlights() => pr.highlighted_notes(clip),
            _ => Vec::new(),
        };
        let undo_before = self.checkpoint_viewed_track();
        match self.nav.active_clip_mut().and_then(|clip| clip.ramp_velocities(&targets)) {
            Some(n) => {
                self.commit_viewed_track(undo_before, "ramp velocity");
                self.send_clip_update();
                self.flash(format!("ramp \u{00b7} {n} notes"));
            }
            None => self.flash("ramp needs notes highlighted \u{00b7} H/L or ctrl+drag"),
        }
    }

    /// `,` `.` `<` `>` on the note grid: the highlight's velocities, or
    /// with nothing highlighted, the note under the cursor's.
    pub(crate) fn velocity_grid_nudge(&mut self, delta: i32) {
        let pr = &self.nav.clip_view.piano_roll;
        let targets = match self.nav.active_clip() {
            Some(clip) if pr.has_highlights() => pr.highlighted_notes(clip),
            Some(clip) => {
                let columns = pr.column_count.max(1);
                let (start, end) = (clip.column_tick(pr.column, columns), clip.column_tick(pr.column + 1, columns));
                let under = clip.notes.iter().position(|n| n.note == pr.cursor_note && n.start_tick < end && n.end_tick() > start);
                under.into_iter().collect()
            }
            None => Vec::new(),
        };
        if !self.velocity_edit(&targets, |v| i32::from(v) + delta) {
            self.flash("no note under the cursor");
        }
    }
}
