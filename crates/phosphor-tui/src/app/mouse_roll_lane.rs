//! The lane under the piano roll's notes, under the mouse.
//!
//! A click in the lane gives it the keys, as `A` does, puts its column
//! cursor on the column clicked, as h and l walk it there, and sets the
//! column to the value of the row clicked — the top row 127, the bottom
//! row the softest. A drag draws a line, as a pencil does in FL Studio or
//! Ableton: every column the pointer crosses is set, the values between
//! two readings of the pointer laid in a straight line, so a quick flick
//! skips none. A drag that strays above or below the lane reads its top or
//! bottom row. Velocity sets the notes that start in each column — only
//! the highlighted ones while notes are highlighted — and a controller
//! lane draws its point, through the same functions its keys call.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::Target;

impl App {
    /// A press on a cell of the lane.
    pub(super) fn press_lane(&mut self, target: Target, event: &MouseEvent, col: u16, value: u8) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.take_roll_for(true) {
            return;
        }
        let at = (i64::from(col), i64::from(value));
        self.lane_line(at, at);
        self.take_hold(target, event, at);
    }

    /// The pointer moved with the lane held: a line from where the pencil
    /// last was to where it is now.
    pub(super) fn drag_lane(&mut self, grab: &mut Grab) {
        let (x, y) = grab.at;
        let Some((_, Target::LaneCell { col, value })) =
            self.mouse.hits.nearest(x, y, |t| matches!(t, Target::LaneRow { .. }))
        else {
            return;
        };
        let to = (i64::from(col), i64::from(value));
        if to != grab.origin {
            self.lane_line(grab.origin, to);
            self.fold_grab(grab);
            grab.origin = to;
        }
    }

    /// A key on the lane's column `col`, as if walked there and pressed:
    /// the wheel's `k`/`j` a step up or down, a right-click's `d` back to
    /// the default (velocity) or the point cleared (a controller). Through
    /// the keys, so a frozen track asks as they ask.
    pub(super) fn lane_key_at(&mut self, col: u16, key: char) {
        if !self.take_roll_for(true) {
            return;
        }
        let roll = &mut self.nav.clip_view.piano_roll;
        roll.column = usize::from(col).min(roll.column_count.saturating_sub(1));
        self.press_code(KeyCode::Char(key), KeyModifiers::NONE);
    }

    /// Set every column from the column of `from` to that of `to`, the
    /// values running in a straight line between theirs, with the column
    /// cursor left on the last — after the question a key asks first, a
    /// frozen track's.
    fn lane_line(&mut self, (from, was): (i64, i64), (to, value): (i64, i64)) {
        if self.clip_view_edit_refused() {
            return;
        }
        let span = (to - from).abs();
        let step = (to - from).signum();
        // The column the pencil was on is set already — unless the line
        // goes nowhere else, when it takes the new value.
        let first = i64::from(span > 0);
        for k in first..=span {
            let v = if span == 0 { value } else { was + (value - was) * k / span };
            self.lane_set((from + k * step) as usize, v as u8);
        }
        let roll = &mut self.nav.clip_view.piano_roll;
        roll.column = (to.max(0) as usize).min(roll.column_count.saturating_sub(1));
    }
}
