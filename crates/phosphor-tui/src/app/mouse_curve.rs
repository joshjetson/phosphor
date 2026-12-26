//! The mouse on the LFO shape editor's plot, as in every drawing synth: a
//! press on a point picks it up and a drag moves it; a press on empty space
//! that comes up where it went down adds a point there, and one dragged up
//! or down bends the segment under it; the right button deletes the point
//! under it. Each is the keys' own step (`phosphor_app::wavetable::
//! curve_edit`), and a whole drag folds into one undo step.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::PlotMap;
use crate::ui::hit::Target;

/// How many columns from a point a press may land and still pick it up.
const PICK_CELLS: u16 = 2;

impl App {
    /// The plot as the last frame drew it.
    fn curve_map(&self) -> Option<PlotMap> {
        self.mouse.hits.find(Target::CurvePlot).map(PlotMap)
    }

    /// A press on the plot: a point under it picked up (or, with the right
    /// button, deleted), and hold of the plot for the drag.
    pub(super) fn press_curve(&mut self, event: &MouseEvent) {
        let Some(map) = self.curve_map() else { return };
        let (x, y) = map.place_of(event.column, event.row);
        let near = self.nav.curve_point_near(x, y, map.reach(PICK_CELLS));
        if matches!(event.kind, MouseEventKind::Down(MouseButton::Right)) {
            if let Some(i) = near {
                self.nav.pick_curve_point(i);
                let step = self.nav.delete_curve_point();
                self.nav.let_go_curve_point();
                self.send_mod_step(step);
            }
            return;
        }
        if let Some(i) = near {
            self.nav.pick_curve_point(i);
        }
        let origin = (i64::from(event.column), i64::from(event.row));
        // A point picked up is put down when the button comes up, as Esc
        // lets go of it.
        self.take_hold(Target::CurvePlot, event, origin).opened = near.is_some();
    }

    /// The plot dragged: the point picked up follows the pointer, or the
    /// segment pressed on bends a step a row.
    pub(super) fn drag_curve(&mut self, grab: &mut Grab) {
        let Some(map) = self.curve_map() else { return };
        let step = if grab.opened {
            let (x, y) = map.place_of(grab.at.0, grab.at.1);
            self.nav.put_curve_point(x, y)
        } else {
            let up = (grab.origin.1 - i64::from(grab.at.1)) - grab.moved.1;
            grab.moved.1 += up;
            let (x, _) = map.place_of(grab.origin.0 as u16, grab.origin.1 as u16);
            self.nav.bend_curve_at(x, up as i32)
        };
        self.send_mod_step(step);
    }

    /// The button up on the plot: a press on empty space that never moved
    /// adds a point where it landed.
    pub(super) fn put_down_curve(&mut self, grab: &Grab) {
        if grab.opened || grab.travelled {
            return;
        }
        let Some(map) = self.curve_map() else { return };
        let (x, y) = map.place_of(grab.pressed.0, grab.pressed.1);
        let step = self.nav.add_curve_point_at(x, y);
        // Added with a click, not carried: let go of it.
        self.nav.let_go_curve_point();
        self.send_mod_step(step);
    }
}
