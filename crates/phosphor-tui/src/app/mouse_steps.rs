//! The step grid under the mouse.
//!
//! A click on a step puts the cursor on it and writes or clears it, as `n`
//! does; the right button clears it, as `x` does. Dragging along the lane
//! paints the steps it crosses the way the first one went — every one on,
//! or every one off — as a drum machine's row of buttons is painted in FL
//! Studio's channel rack. A click on a lane's name picks the lane, as `[`
//! and `]` walk to it. Everything goes through the grid's ops, which ask
//! about a frozen track as the keys' do.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use phosphor_app::sequencer::ops::SeqOp;

use super::mouse_drag::Grab;
use super::*;
use crate::state::SeqBand;
use crate::ui::hit::{Target, ViewTab};

impl App {
    /// A press on a step or a lane's name.
    pub(super) fn press_step(&mut self, target: Target, event: &MouseEvent) {
        self.open_tab(ViewTab::Main(ClipTab::Sequencer));
        let cv = &self.nav.clip_view;
        if self.nav.focused_pane != Pane::ClipView || cv.focus != ClipViewFocus::PianoRoll || cv.clip_tab != ClipTab::Sequencer {
            return;
        }
        // The grid has the cursor, as Esc walks back to it from a panel.
        self.nav.clip_view.sequencer.focus_band(SeqBand::Grid);
        match target {
            Target::SeqLane(lane) => self.sequencer_op(SeqOp::SelectLane(lane as u8)),
            Target::SeqStep(step) => self.sequencer_op(SeqOp::SelectStep(step as u8)),
            Target::Step(lane, step) => {
                self.sequencer_op(SeqOp::SelectLane(lane as u8));
                self.sequencer_op(SeqOp::SelectStep(step as u8));
                let right = matches!(event.kind, MouseEventKind::Down(MouseButton::Right));
                self.sequencer_op(if right { SeqOp::ClearStep } else { SeqOp::ToggleStep });
                // What the press made of the step is what the drag paints.
                let on = self.step_is_on();
                let grab = self.take_hold(target, event, (lane as i64, i64::from(on)));
                grab.moved = (step as i64, 0);
            }
            _ => {}
        }
    }

    /// The pointer moved along the lane: every step from the last one
    /// painted to the one under it painted the same way.
    pub(super) fn drag_steps(&mut self, grab: &mut Grab) {
        let Some((_, Target::Step(lane, step))) = self.mouse.hits.at_where(grab.at.0, grab.at.1, |t| matches!(t, Target::Step(..)))
        else {
            return;
        };
        let (pressed, on) = (grab.origin.0 as usize, grab.origin.1 != 0);
        let last = grab.moved.0 as usize;
        if lane != pressed || step == last {
            return;
        }
        // The pointer can cross several steps between two passes.
        let (from, to) = if step > last { (last + 1, step) } else { (step, last - 1) };
        for s in from..=to {
            self.sequencer_op(SeqOp::SelectStep(s as u8));
            if self.step_is_on() != on {
                self.sequencer_op(if on || grab.button == MouseButton::Left { SeqOp::ToggleStep } else { SeqOp::ClearStep });
                self.fold_grab(grab);
            }
            if self.nav.question_is_up() {
                return;
            }
        }
        grab.moved.0 = step as i64;
    }

    /// Whether the step under the grid's cursor plays.
    fn step_is_on(&self) -> bool {
        self.nav.current_track().and_then(|t| t.sequencer.as_deref()).is_some_and(|s| s.step().on)
    }
}
