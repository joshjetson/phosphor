//! The drawn keyboards under the mouse: the note names down the piano
//! roll, the sampler's band of pads and the chordulator's keys.
//!
//! A key pressed plays its note for as long as the button is held, through
//! the door the computer keyboard plays through — so it is heard on the
//! selected track, recorded while recording, and on the sampler's band it
//! moves the pad cursor to the key, as a note from a controller does.
//! Dragging along the keys plays each one the pointer reaches.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::Target;

impl App {
    /// A press on a key of a drawn keyboard.
    pub(super) fn press_key(&mut self, target: Target, event: &MouseEvent, note: u8) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        self.play_live_note(note, true);
        self.take_hold(target, event, (0, 0)).sounding = Some(note);
    }

    /// The pointer moved with a key held: the key it reached on the same
    /// keyboard plays instead.
    pub(super) fn drag_keys(&mut self, grab: &mut Grab) {
        let Target::PianoKey(room, _) = grab.target else { return };
        let same = |t: Target| matches!(t, Target::PianoKey(r, _) if r == room);
        let Some((_, Target::PianoKey(_, note))) = self.mouse.hits.at_where(grab.at.0, grab.at.1, same) else {
            return;
        };
        if grab.sounding == Some(note) {
            return;
        }
        if let Some(old) = grab.sounding.take() {
            self.play_live_note(old, false);
        }
        self.play_live_note(note, true);
        grab.sounding = Some(note);
    }
}
