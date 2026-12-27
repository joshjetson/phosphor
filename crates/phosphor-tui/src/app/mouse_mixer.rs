//! The mouse in the mixer: a click puts the cursor on a strip's control as
//! h/l and j/k walk it there, and throws a switch as Enter does; a double
//! click puts a knob or a fader back to its default, as Backspace does; a
//! drag turns a knob or a fader through the held keys (see
//! `mouse_controls`), one undo step for the gesture; the wheel turns the
//! control the cursor is on and scrolls the strips anywhere else.

use super::*;
use crate::ui::hit::{MixHit, Target};
use phosphor_app::state::mixer_view::MixControl;

impl App {
    /// A click in the mixer; `double` when it is the second of two.
    pub(super) fn click_mixer(&mut self, place: MixHit, double: bool) {
        match place {
            MixHit::Room => {}
            MixHit::Scroll(right) => {
                let page = self.nav.mixer.fit.max(1) as i32;
                self.nav.scroll_strips(if right { page } else { -page });
            }
            MixHit::Strip(row) => self.point_mixer(row, None),
            MixHit::Control(row, control) => {
                self.point_mixer(row, Some(control));
                if control.is_switch() {
                    self.throw_mix_switch(control);
                } else if double {
                    self.reset_mix();
                }
            }
        }
    }

    /// The mixer's cursor onto strip `row`, and onto `control` when one is
    /// given; a hold elsewhere let go, as Esc lets go of it.
    pub(super) fn point_mixer(&mut self, row: usize, control: Option<MixControl>) {
        if row >= self.nav.tracks.len() {
            return;
        }
        let here = self.nav.track_cursor == row && control.is_none_or(|c| self.nav.mix_control() == c);
        if !here {
            self.nav.mixer.held = false;
        }
        self.nav.track_cursor = row;
        if control.is_some() {
            self.nav.mixer.control = control;
        }
        self.nav.keep_strip_in_view();
    }

    /// The wheel over the mixer, where it does not turn the control the
    /// cursor is on: the strips along, a strip a notch.
    pub(super) fn wheel_mixer(&mut self, down: bool) {
        self.nav.scroll_strips(if down { 1 } else { -1 });
    }

    /// Whether `target` is a control of the mixer a drag or the wheel
    /// turns: a knob or a fader, not a switch.
    pub(super) fn mixer_turns(target: Target) -> bool {
        matches!(target, Target::Mixer(MixHit::Control(_, control)) if !control.is_switch())
    }

    /// Whether the mixer's cursor is on `target` now.
    pub(super) fn mixer_picked(&self, target: Target) -> bool {
        match target {
            Target::Mixer(MixHit::Control(row, control)) => {
                self.nav.mixer.open && self.nav.track_cursor == row && self.nav.mix_control() == control
            }
            _ => false,
        }
    }
}
