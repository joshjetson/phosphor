//! The lane under the piano roll's notes: the notes' velocities, or one
//! of the clip's controller streams.
//!
//! One strip with one set of keys, whatever it shows. `A` opens it and
//! gives it the keys, `A` again hands them back to the note grid, Esc
//! closes it, `[` and `]` step through what it can show — velocity first,
//! as every DAW's note lane opens on it, then mod, bend, aftertouch and any
//! controller the clip recorded, and last `poly at`: the key pressure of
//! the note on the cursor's row. h and l walk the columns the note grid
//! walks; k and j raise and lower the value (K and J four times as far),
//! `r` ramps and `d` clears a controller's point or puts the notes back
//! to the default velocity.

use super::arrows::{capital, Arrows};
use super::*;
use crate::state::{AutomationStream, LaneKind};

/// How far a press of k or j moves a value, and a press of K or J.
const LANE_STEP: i32 = 4;
const LANE_STRIDE: i32 = 16;

impl App {
    /// A key while the lane has the keys.
    pub(crate) fn lane_key(&mut self, key: crossterm::event::KeyEvent) {
        let velocity = self.current_lane() == Some(LaneKind::Velocity);
        let step = |app: &mut Self, delta: i32| {
            if velocity {
                app.velocity_lane_nudge(delta);
            } else {
                app.automation_draw(delta);
            }
        };
        match capital(key, Arrows::UpDown).code {
            KeyCode::Char('h') | KeyCode::Left => self.nav.clip_view.piano_roll.move_column_left(),
            KeyCode::Char('l') | KeyCode::Right => self.nav.clip_view.piano_roll.move_column_right(),
            KeyCode::Char('k') | KeyCode::Up => step(self, LANE_STEP),
            KeyCode::Char('j') | KeyCode::Down => step(self, -LANE_STEP),
            KeyCode::Char('K') => step(self, LANE_STRIDE),
            KeyCode::Char('J') => step(self, -LANE_STRIDE),
            KeyCode::Char('[') => self.automation_cycle_stream(-1),
            KeyCode::Char(']') => self.automation_cycle_stream(1),
            KeyCode::Char('d') if velocity => self.velocity_reset(),
            KeyCode::Char('d') => self.automation_clear_point(),
            KeyCode::Char('r') if velocity => self.velocity_ramp(),
            KeyCode::Char('r') => self.automation_ramp(),
            KeyCode::Char('A') => self.toggle_automation_lane(),
            KeyCode::Esc => self.close_automation_lane(),
            _ => {}
        }
    }

    /// The controller streams the viewed clip offers, or empty when no clip
    /// is in view.
    #[cfg(test)]
    pub(crate) fn automation_streams(&self) -> Vec<AutomationStream> {
        self.nav.active_clip().map(|c| c.control_streams()).unwrap_or_default()
    }

    /// What the lane shows, its index clamped to what the clip offers; the
    /// key-pressure lane on the cursor's key.
    pub(crate) fn current_lane(&self) -> Option<LaneKind> {
        let pr = &self.nav.clip_view.piano_roll;
        Some(self.nav.active_clip()?.lane_at(pr.automation_lane, pr.cursor_note))
    }

    /// The controller stream the lane shows; `None` while it shows
    /// velocity.
    pub(crate) fn current_automation_stream(&self) -> Option<AutomationStream> {
        match self.current_lane()? {
            LaneKind::Control(stream) => Some(stream),
            LaneKind::Velocity => None,
        }
    }

    /// Open the lane and give it the keys, or (if already focused) hand the
    /// keys back to the note grid. Toggled with `A` from the piano roll.
    pub(crate) fn toggle_automation_lane(&mut self) {
        let pr = &mut self.nav.clip_view.piano_roll;
        if pr.automation_open && pr.automation_focus {
            pr.automation_focus = false;
            self.flash("note grid has the keys \u{00b7} A for the lane");
        } else {
            pr.automation_open = true;
            pr.automation_focus = true;
            self.flash(self.lane_words());
        }
    }

    /// What the lane is and its keys, for the status line.
    fn lane_words(&self) -> String {
        match self.current_lane() {
            Some(LaneKind::Control(stream)) => {
                format!("{} lane \u{00b7} kj draw \u{00b7} [ ] lane \u{00b7} d clear", stream.label())
            }
            _ => "velocity lane \u{00b7} kj set \u{00b7} [ ] lane \u{00b7} d reset".to_string(),
        }
    }

    /// Close the lane entirely (Esc from a focused lane).
    pub(crate) fn close_automation_lane(&mut self) {
        let pr = &mut self.nav.clip_view.piano_roll;
        pr.automation_open = false;
        pr.automation_focus = false;
    }

    /// Point the lane at the next or previous thing it can show.
    pub(crate) fn automation_cycle_stream(&mut self, delta: i32) {
        let count = self.nav.active_clip().map_or(0, |c| c.lanes().len());
        if count == 0 {
            return;
        }
        let pr = &mut self.nav.clip_view.piano_roll;
        let cur = pr.automation_lane.min(count - 1) as i32;
        pr.automation_lane = (cur + delta).rem_euclid(count as i32) as usize;
        self.flash(self.lane_words());
    }

    /// A click or a drag set the lane to `value` at column `col`: the
    /// notes' velocity there, or a controller's point.
    pub(crate) fn lane_set(&mut self, col: usize, value: u8) {
        if self.current_lane() == Some(LaneKind::Velocity) {
            self.velocity_column_set(col, value);
        } else {
            self.automation_set(col, value);
        }
    }

    /// Raise or lower the curve at the cursor column, drawing a point there.
    /// A sweep of these — held, or walked across columns — folds into one
    /// undo step; the value carries between columns so a ramp is just h then
    /// k, k, k.
    pub(crate) fn automation_draw(&mut self, delta: i32) {
        let Some(stream) = self.current_automation_stream() else { return };
        let (col, col_count) = {
            let pr = &self.nav.clip_view.piano_roll;
            (pr.column, pr.column_count.max(1))
        };
        // Start from what this column already holds — which, because a value
        // holds until the next event, is the value carried from the last
        // column drawn. An untouched lane reads zero, so a ramp is built by
        // walking right and pressing up.
        let current = self
            .nav
            .active_clip()
            .and_then(|c| c.control_value_at_column(stream, col, col_count))
            .unwrap_or(0);
        self.automation_set(col, (i32::from(current) + delta).clamp(0, 127) as u8);
    }

    /// Draw a point of `value` at column `col` of the stream the lane
    /// shows — the one write the keys' rides and the mouse's pencil share.
    /// A sweep of them folds into one undo step.
    fn automation_set(&mut self, col: usize, value: u8) {
        let Some(stream) = self.current_automation_stream() else { return };
        let Some((track_idx, _)) = self.nav.clip_view_target else { return };
        let col_count = self.nav.clip_view.piano_roll.column_count.max(1);
        let undo_before = self.checkpoint_viewed_track();
        let set = self.nav.active_clip_mut().is_some_and(|clip| clip.set_control_point(stream, col, col_count, value));
        if !set {
            // Only a key's pressure refuses: it has no note here to press.
            self.flash("no note here \u{00b7} poly at lives on a note");
            return;
        }
        self.commit_viewed_track_coalesced(
            undo_before,
            "automation",
            crate::state::undo::UndoGesture::Automation { track_idx },
        );
        self.send_clip_update();
    }

    /// Pull a straight line back from the cursor column to the stream's
    /// previous point. The far end is drawn first with jk; r fills the gap.
    /// One undo step — a ramp is one deliberate action, not a sweep.
    pub(crate) fn automation_ramp(&mut self) {
        let Some(stream) = self.current_automation_stream() else { return };
        let (col, col_count) = {
            let pr = &self.nav.clip_view.piano_roll;
            (pr.column, pr.column_count.max(1))
        };
        let undo_before = self.checkpoint_viewed_track();
        let written = self
            .nav
            .active_clip_mut()
            .and_then(|c| c.ramp_control_to(stream, col, col_count));
        match written {
            None => self.flash("ramp needs a point here and one earlier \u{00b7} draw with jk"),
            Some(0) => self.flash("nothing between the points to fill"),
            Some(n) => {
                self.commit_viewed_track(undo_before, "ramp automation");
                self.send_clip_update();
                self.flash(format!("ramp \u{00b7} {n} points"));
            }
        }
    }

    /// Remove the stream's point in the cursor column.
    pub(crate) fn automation_clear_point(&mut self) {
        let Some(stream) = self.current_automation_stream() else { return };
        let (col, col_count) = {
            let pr = &self.nav.clip_view.piano_roll;
            (pr.column, pr.column_count.max(1))
        };
        let undo_before = self.checkpoint_viewed_track();
        let cleared = self
            .nav
            .active_clip_mut()
            .map(|c| c.clear_control_point(stream, col, col_count))
            .unwrap_or(false);
        if cleared {
            self.commit_viewed_track(undo_before, "clear automation point");
            self.send_clip_update();
        }
    }
}
