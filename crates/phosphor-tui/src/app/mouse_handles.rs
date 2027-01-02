//! The mouse on a picture's handles: a band's dot on the EQ's curve, a
//! filter's corner, an envelope's corners, a compressor's threshold.
//!
//! A press picks the handle's first control, as a click on its knob does,
//! and takes hold. A drag turns its controls through the functions their
//! keys call — one as the pointer goes across, one as it goes up, both at
//! once, as a dot drags in every plugin that draws one. A control drawn on a
//! scale that stays put — frequency across a curve, decibels up it — is
//! turned until the handle stands under the pointer again, read off where
//! the newest frame drew it: the dot follows the hand, whatever the width of
//! the screen or the size of the control's step. A control whose picture
//! redraws to fit as it changes (an envelope, drawn to its own length) turns
//! a key's step a cell, right and up more. The whole drag is one undo step.
//!
//! A double click types the first control's value, as its knob's does; on
//! an EQ band's dot it switches the band on or off, as a double click takes
//! a band out in Pro-Q. The wheel turns the handle's third control where it
//! has one — a band's Q.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Control, Handle, Pull, Target};

/// The most steps one pull takes toward the pointer: a flick across a wide
/// curve gets there in a few frames without a burst of hundreds of turns.
const MOST_STEPS: i32 = 24;

/// Pulls in a row that left the handle where it was, at which it is taken
/// to be at the end of its travel and left until the pointer moves: a step
/// smaller than a cell takes a few doubled pulls to show, so this is more
/// than one.
const STUCK: u8 = 6;

/// A cell of the screen.
type Cell = (u16, u16);

/// How a drag pulling a handle toward the pointer is getting on.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Chase {
    /// The frame the handle was last read from, where it stood then, and
    /// where the pointer was.
    seen: Option<(u64, Cell, Cell)>,
    /// Cells the handle moved a step, across and up, as the last pull
    /// showed; `None` until a pull has shown it.
    rate: [Option<f32>; 2],
    /// The steps the last pull took each way, in the screen's directions.
    last: [i32; 2],
    /// Pulls in a row each way that did not move the handle.
    stuck: [u8; 2],
}

impl App {
    /// A press on a handle: its first control picked, and hold of it. A
    /// double click waits for the button to come up without a drag, as a
    /// knob's does (see `put_down`).
    pub(super) fn press_handle(&mut self, handle: Handle, event: &MouseEvent, double: bool) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        self.click_handle(handle, false);
        let at = (i64::from(event.column), i64::from(event.row));
        self.take_hold(Target::Handle(handle), event, at).double = double;
    }

    /// A click on a handle: its first control picked. A double click
    /// switches an EQ band on or off, and types any other's value.
    pub(super) fn click_handle(&mut self, handle: Handle, double: bool) {
        let Some(first) = handle.first() else { return };
        self.click_control(first, false);
        if !double {
            return;
        }
        if matches!(first, Control::EqParam(..)) {
            // Behind the keys' gate, as `o` is.
            if !self.clip_view_edit_refused() {
                self.toggle_eq_band();
            }
        } else if first.types(&self.nav) {
            self.click_control(first, true);
        }
    }

    /// A held handle dragged: its step-a-cell controls turned by the cells
    /// crossed since the last settle, its following ones pulled toward the
    /// pointer.
    pub(super) fn drag_handle(&mut self, grab: &mut Grab) {
        let Target::Handle(handle) = grab.target else { return };
        let total = (i64::from(grab.at.0) - grab.origin.0, grab.origin.1 - i64::from(grab.at.1));
        let crossed = [(total.0 - grab.moved.0) as i32, (total.1 - grab.moved.1) as i32];
        grab.moved = total;
        for (pull, steps) in [handle.across, handle.up].into_iter().zip(crossed) {
            if let Some(pull) = pull.filter(|p| !p.follows) {
                self.pull(pull, steps);
            }
        }
        grab.chasing = self.chase(grab, handle);
    }

    /// One pull of a handle's following controls toward the pointer, once
    /// the newest frame has shown where the last pull left it. Answers
    /// whether it is still on its way, for the next pass to pull again.
    fn chase(&mut self, grab: &mut Grab, handle: Handle) -> bool {
        let pulls = [handle.across.filter(|p| p.follows), handle.up.filter(|p| p.follows)];
        if pulls.iter().all(Option::is_none) {
            return false;
        }
        let drawn = self.mouse.hits.drawn;
        let Some(rect) = self.mouse.hits.find(Target::Handle(handle)) else { return false };
        let here = (rect.x, rect.y);
        let chase = &mut grab.chase;
        if let Some((frame, was, pointer)) = chase.seen {
            if frame == drawn {
                // Not drawn since the last pull: wait for the frame.
                return true;
            }
            // How far the last pull moved it, a step, each way.
            let moved = [i32::from(here.0) - i32::from(was.0), i32::from(was.1) - i32::from(here.1)];
            for (((steps, moved), rate), stuck) in chase.last.iter().zip(moved).zip(&mut chase.rate).zip(&mut chase.stuck) {
                if *steps == 0 {
                    continue;
                }
                let per = moved as f32 / *steps as f32;
                if per > 0.0 {
                    *rate = Some(per);
                    *stuck = 0;
                } else {
                    // Nothing yet: smaller steps than a cell, or the end of
                    // the travel. Twice the steps next time tells which.
                    *rate = Some(rate.unwrap_or(1.0) / 2.0);
                    *stuck = stuck.saturating_add(1);
                }
            }
            if pointer != grab.at {
                chase.stuck = [0; 2];
            }
        }
        let off = [i32::from(grab.at.0) - i32::from(here.0), i32::from(here.1) - i32::from(grab.at.1)];
        let mut steps = [0; 2];
        for axis in 0..2 {
            if pulls[axis].is_none() || chase.stuck[axis] >= STUCK || off[axis] == 0 {
                continue;
            }
            steps[axis] = match chase.rate[axis] {
                // The first pull is one step, to learn how far a step goes.
                None => off[axis].signum(),
                // Nearer than half a step: as close as it can get.
                Some(rate) if (off[axis].abs() as f32) * 2.0 < rate => 0,
                Some(rate) => ((off[axis] as f32 / rate.max(0.01)).round() as i32).clamp(-MOST_STEPS, MOST_STEPS),
            };
            if steps[axis] == 0 && chase.rate[axis].is_none_or(|r| r <= 1.0) {
                steps[axis] = off[axis].signum();
            }
        }
        chase.seen = Some((drawn, here, grab.at));
        chase.last = steps;
        for (pull, n) in pulls.into_iter().zip(steps) {
            if let Some(pull) = pull {
                self.pull(pull, n);
            }
        }
        steps != [0; 2]
    }

    /// `pull`'s control turned `steps` in the screen's direction — right or
    /// up more, or less where the pull runs reversed — by the keys' own
    /// functions, its knob picked as a click picks it.
    fn pull(&mut self, pull: Pull, steps: i32) {
        let steps = if pull.reversed { -steps } else { steps };
        if steps == 0 {
            return;
        }
        match pull.control {
            Control::EqParam(band, control) => self.turn_eq_band(band, control, steps, false),
            control => {
                self.click_control(control, false);
                self.turn(Target::Control(control), steps, false);
            }
        }
    }

    /// The wheel on a picked handle: its wheel's control a step, or its
    /// first.
    pub(super) fn wheel_handle(&mut self, handle: Handle, step: i32) {
        match handle.wheel {
            Some(control) => self.pull(Pull::step(control), step),
            None => {
                if let Some(pull) = handle.across.or(handle.up) {
                    self.pull(Pull { follows: false, ..pull }, step);
                }
            }
        }
    }

    /// Whether any of `handle`'s controls is the one the keys are on: the
    /// wheel turns a handle only then, as it turns a knob.
    pub(super) fn handle_picked(&self, handle: Handle) -> bool {
        handle.controls().any(|c| self.is_picked(Target::Control(c)))
    }
}
