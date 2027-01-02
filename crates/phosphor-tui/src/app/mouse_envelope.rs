//! The mouse on an automation lane, as in every DAW's arrangement: a click
//! on the lane adds a point on the line there; a press on a point picks it
//! up and a drag moves it — along the grid in time, a dot of height a row
//! up or down, so the lane's three rows never cap how far it goes; a drag
//! from empty lane draws a straight ramp; a drag up or down that starts on
//! the line between two points bends that segment, as `,` and `.` (a
//! click there still adds a point, so `0` and the lane's menu straighten
//! it); the right button deletes the
//! point under it. A press gives the lane the keys, as Enter does, and each
//! gesture is one undo step. Every edit is the keys' own
//! (`envelope_keys`, `phosphor_app::envelope::edit`).

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::Target;

/// How far a press may land from a point, in columns, and still pick it up.
const PICK_CELLS: i64 = 1;

/// How far along the travel one row of drag moves a value: a dot of the
/// lane's twelve.
const ROW_STEP: f32 = 1.0 / 12.0;

/// Positions ride in a grab's whole-number origin at this scale.
const SCALE: f32 = 10_000.0;

impl App {
    /// A press on track `track`'s lane: the lane takes the keys; a point
    /// near the press is picked up (or, with the right button, deleted),
    /// and the press takes hold for the drag.
    pub(super) fn press_envelope(&mut self, target: Target, event: &MouseEvent, track: usize) {
        if !self.reach(Pane::Tracks) {
            return;
        }
        self.nav.track_cursor = track;
        self.nav.track_selected = false;
        self.nav.set_cursor_on_lane(true);
        self.nav.automation.editing = true;
        self.nav.keep_cursor_in_view();
        let Some(tick) = self.lane_tick(event.column) else { return };
        let near = self.lane_point_near(event.column);
        // The right button deletes the point under it; on empty lane it
        // opens the lane's menu there (see `panel_menu`).
        if matches!(event.kind, MouseEventKind::Down(MouseButton::Right)) {
            match near {
                Some(i) => {
                    self.nav.automation.held = Some(i);
                    self.press_code(KeyCode::Char('d'), KeyModifiers::NONE);
                }
                None => {
                    let at = self.grid_place(tick).max(0);
                    self.open_lane_menu(track, Some(at), (event.column, event.row));
                }
            }
            return;
        }
        let (at, position) = match near.and_then(|i| self.nav.tracks.get(track)?.automation.shown_lane()?.points.get(i).copied()) {
            Some(point) => (point.tick, point.position),
            None => {
                let at = self.grid_place(tick).max(0);
                (at, self.lane_position_at(track, at))
            }
        };
        self.nav.automation.held = near;
        self.nav.automation.cursor = at;
        // A press on the line itself between two points bends that segment
        // as the drag goes up or down, as `,` and `.` do.
        let bends = near.is_none() && self.on_segment(track, tick, event.row);
        if bends {
            self.nav.automation.cursor = tick;
        }
        let grab = self.take_hold(target, event, (at, (position * SCALE) as i64));
        grab.opened = near.is_some();
        grab.bends = bends;
    }

    /// Whether row `y` at `tick` is where track `track`'s lane draws its
    /// line, between two of its points — the drawing's own rounding, so
    /// the cell the eye sees the line in is the one that takes it.
    fn on_segment(&self, track: usize, tick: i64, y: u16) -> bool {
        let Some(rect) = self.mouse.hits.tallest(Target::Envelope(track)) else { return false };
        let Some(lane) = self.nav.tracks.get(track).and_then(|t| t.automation.shown_lane()) else { return false };
        if !matches!(lane.neighbours(tick), (Some(_), Some(_))) {
            return false;
        }
        let levels = usize::from(rect.height) * 4;
        let position = self.lane_position_at(track, tick);
        let level = ((1.0 - position.clamp(0.0, 1.0)) * (levels.saturating_sub(1)) as f32).round() as usize;
        rect.y + (level / 4) as u16 == y
    }

    /// The line dragged up or down from where it was pressed: the segment
    /// bent a step a row, through `,` and `.`.
    fn drag_bend(&mut self, grab: &mut Grab) {
        let up = i64::from(grab.pressed.1) - i64::from(grab.at.1);
        let steps = up - grab.moved.1;
        grab.moved.1 = up;
        let key = if steps > 0 { '.' } else { ',' };
        for _ in 0..steps.unsigned_abs() {
            self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
        }
    }

    /// The point of the cursor track's shown lane drawn nearest column `x`,
    /// when one is within [`PICK_CELLS`].
    fn lane_point_near(&self, x: u16) -> Option<usize> {
        let (ruler, view) = self.lane_view()?;
        let lane = self.nav.current_track()?.automation.shown_lane()?;
        let w = usize::from(ruler.width);
        let col = i64::from(x) - i64::from(ruler.x);
        lane.points
            .iter()
            .enumerate()
            .map(|(i, p)| (i, (view.column(p.tick, w) - col).abs()))
            .filter(|&(_, d)| d <= PICK_CELLS)
            .min_by_key(|&(_, d)| d)
            .map(|(i, _)| i)
    }

    /// The lane dragged: the point picked up follows the pointer, or the
    /// ramp from the press is drawn to it — worked out afresh from the
    /// press each time, so a drag back over the way it came takes back
    /// what it drew.
    pub(super) fn drag_envelope(&mut self, grab: &mut Grab) {
        if grab.bends {
            return self.drag_bend(grab);
        }
        let Some(tick) = self.lane_tick(grab.at.0) else { return };
        let to_tick = self.grid_place(tick).max(0);
        let rows = i64::from(grab.pressed.1) - i64::from(grab.at.1);
        let from = (grab.origin.0, grab.origin.1 as f32 / SCALE);
        let to_position = (from.1 + rows as f32 * ROW_STEP).clamp(0.0, 1.0);
        if grab.opened {
            let Some(held) = self.nav.automation.held else { return };
            let moved = self.edit_lane("move automation point", None, |lane| lane.move_point(held, to_tick, to_position)).flatten();
            if let Some(at) = moved {
                self.nav.automation.held = Some(at);
                if let Some(p) = self.nav.current_track().and_then(|t| t.automation.shown_lane()).and_then(|l| l.points.get(at)) {
                    self.nav.automation.cursor = p.tick;
                }
            }
        } else {
            if !self.take_back(grab) {
                return;
            }
            self.edit_lane("draw automation", None, |lane| lane.ramp(from, (to_tick, to_position)));
            self.nav.automation.cursor = to_tick;
        }
        self.say_lane_here();
    }

    /// The button up on the lane: a press on empty lane that never moved
    /// adds a point on the line where it landed; a point carried is let go.
    pub(super) fn put_down_envelope(&mut self, grab: &Grab) {
        if grab.opened {
            self.nav.automation.held = None;
            return;
        }
        if grab.travelled {
            return;
        }
        let at = grab.origin.0;
        let position = grab.origin.1 as f32 / SCALE;
        self.edit_lane("add automation point", None, |lane| lane.write(at, position));
        self.say_lane_here();
    }

    /// A click on a lane's header: the cursor onto the lane, as `j` walks
    /// there; a double click picks its control, as `c`.
    pub(super) fn click_lane_head(&mut self, track: usize, double: bool) {
        if !self.reach(Pane::Tracks) {
            return;
        }
        self.nav.track_cursor = track;
        self.nav.track_selected = false;
        self.nav.set_cursor_on_lane(true);
        self.nav.keep_cursor_in_view();
        if double {
            self.open_lane_picker();
        }
    }
}
