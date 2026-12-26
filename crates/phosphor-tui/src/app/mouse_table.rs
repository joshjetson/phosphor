//! The mouse on the table editor's frame, as in every drawing wavetable
//! editor: a press draws the column under it at the level under it, and a
//! drag draws on, every column between two pointer places drawn in a line
//! — a terminal reports the pointer a cell at a time at best, and skips
//! cells when it moves fast. The whole drag is one undo step.

use crossterm::event::MouseEvent;

use super::mouse_drag::Grab;
use super::*;
use crate::ui::PlotMap;
use crate::ui::hit::Target;

impl App {
    /// The frame's plot as the last frame drew it.
    fn table_map(&self) -> Option<PlotMap> {
        self.mouse.hits.find(Target::TablePlot).map(PlotMap)
    }

    /// A press on the frame: the column under it drawn, and hold of the
    /// plot for the drag.
    pub(super) fn press_table(&mut self, event: &MouseEvent) {
        let Some(map) = self.table_map() else { return };
        let at = map.place_of(event.column, event.row);
        let step = self.nav.draw_table_line(at, at);
        self.send_mod_step(step);
        let origin = (i64::from(event.column), i64::from(event.row));
        self.take_hold(Target::TablePlot, event, origin);
    }

    /// The frame dragged: a line from where the pointer last was to where
    /// it is. `moved` keeps the last place, as an offset from the press.
    pub(super) fn drag_table(&mut self, grab: &mut Grab) {
        let Some(map) = self.table_map() else { return };
        let last = ((grab.origin.0 + grab.moved.0) as u16, (grab.origin.1 + grab.moved.1) as u16);
        let step = self.nav.draw_table_line(map.place_of(last.0, last.1), map.place_of(grab.at.0, grab.at.1));
        grab.moved = (i64::from(grab.at.0) - grab.origin.0, i64::from(grab.at.1) - grab.origin.1);
        self.send_mod_step(step);
    }
}
