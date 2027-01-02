//! The take editor's notes under the mouse: a click picks a note — with
//! Shift, widens the notes picked to it — and a drag up or down moves the
//! notes picked a semitone a row, through the same road `k`/`j` take, the
//! whole drag one undo step. A frozen track asks first, as its keys do.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Target, ViewTab};

impl App {
    /// A press on a note of the take: picked, and held for a drag.
    pub(super) fn press_pitch(&mut self, target: Target, event: &MouseEvent, note: usize) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) || !self.reach_tab(ViewTab::Main(ClipTab::PianoRoll)) {
            return;
        }
        let Some(open) = self.nav.pitch.open.clone() else { return };
        if self.ask_unfreeze_to_edit(open.track) {
            return;
        }
        let count = self.nav.pitch_notes().map_or(0, |n| n.notes.len());
        let widen = event.modifiers.contains(KeyModifiers::SHIFT);
        // A press inside the notes picked keeps them picked, so a run can
        // be dragged together.
        let inside = open.picked().contains(&note) && open.picked().len() > 1;
        if let Some(open) = self.nav.pitch.open.as_mut() {
            if !inside {
                open.go(note, count, widen);
            }
        }
        if let Some(notes) = self.nav.pitch_notes() {
            let range = self.nav.pitch.open.as_ref().map_or(note..note + 1, |o| o.picked());
            self.flash(super::pitch_edit::pitch_words(&notes, range));
        }
        self.take_hold(target, event, (0, i64::from(event.row))).moved = (0, 0);
    }

    /// The pointer moved with a note held: the notes picked follow it a
    /// semitone a row.
    pub(super) fn drag_pitch(&mut self, grab: &mut Grab) {
        let rows = grab.origin.1 - i64::from(grab.at.1);
        if rows == grab.moved.1 {
            return;
        }
        self.move_pitch((rows - grab.moved.1) as f64 * 100.0);
        grab.moved.1 = rows;
        self.fold_grab(grab);
    }
}
