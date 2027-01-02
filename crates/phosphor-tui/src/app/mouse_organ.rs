//! The organ's drawbars under the mouse.
//!
//! A press on a bar puts the keys' cursor on it, as h and l walk there, and
//! pulls it to the position of the cell pressed — its footage pushes it all
//! the way in. A drag along it pulls it to the cell under the pointer, a
//! step a cell as j and k step it, down pulling it out as on the console;
//! a drag that strays above or below the bar reads its end. The wheel steps
//! the bar under the pointer, down pulling it out. A double click types
//! the set's registration, as Enter does. The whole gesture is one undo
//! step (`mouse_drag`).

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Target, ViewTab};

impl App {
    /// A press on a cell of a drawbar.
    pub(super) fn press_drawbar(&mut self, target: Target, event: &MouseEvent, param: usize, level: u8, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.reach_tab(ViewTab::Main(ClipTab::InstConfig)) {
            return;
        }
        self.nav.clip_view.synth_param_cursor = param;
        self.pull_drawbar(param, level);
        let grab = self.take_hold(target, event, (param as i64, i64::from(level)));
        grab.double = double;
    }

    /// The pointer moved with a drawbar held: the bar pulled to the cell
    /// of its own under the pointer's row.
    pub(super) fn drag_drawbar(&mut self, grab: &mut Grab) {
        let Target::Drawbar { param, .. } = grab.target else { return };
        let (x, y) = (grab.pressed.0, grab.at.1);
        let Some((_, Target::Drawbar { level, .. })) =
            self.mouse.hits.nearest(x, y, |t| matches!(t, Target::Drawbar { param: p, .. } if p == param))
        else {
            return;
        };
        if i64::from(level) != grab.origin.1 {
            self.pull_drawbar(param, level);
            self.fold_grab(grab);
            grab.moved.1 += i64::from(level) - grab.origin.1;
            grab.origin.1 = i64::from(level);
        }
    }

    /// The wheel over a drawbar: a step, down pulling it out.
    pub(super) fn wheel_drawbar(&mut self, param: usize, down: bool) {
        if !self.reach_tab(ViewTab::Main(ClipTab::InstConfig)) {
            return;
        }
        self.nav.clip_view.synth_param_cursor = param;
        if !self.clip_view_edit_refused() {
            self.turn_synth(if down { 1 } else { -1 });
        }
    }

    /// Drawbar `param` pulled to `position` (0-8), heard at once — behind
    /// the keys' gate: a frozen track asks to unfreeze first.
    pub(crate) fn pull_drawbar(&mut self, param: usize, position: u8) {
        if self.clip_view_edit_refused() {
            return;
        }
        // A place on the drawbar, not a turn: off its lane, where it is put.
        let lane = phosphor_app::envelope::Param::Control(phosphor_app::lfo::Target::Instrument(param));
        self.nav.take_over_lane(self.nav.track_cursor, lane);
        self.nav.set_synth_param(param, phosphor_dsp::organ::drawbar_value(position));
        self.send_panel_param(param);
    }
}
