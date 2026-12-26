//! The CS-80's face under the mouse: its ribbon, and its keys pressed
//! harder.
//!
//! The ribbon bends from wherever it is first touched (V [OM p.18]): a
//! press sends the bend's centre and is the reference, a drag left or right
//! bends by how far it has gone in whole ribbon widths, and letting go
//! springs back at once. It is sent as a pitch bend through the door a
//! controller's messages take, so it is heard and recorded as a wheel is;
//! with the bend lever on RIBBON the CS-80 plays it by the ribbon's law. A
//! performance, not an edit: nothing lands on the undo stack.
//!
//! A key on the face plays as any drawn key. The first move decides the
//! drag's way: across, it glides from key to key as the other keyboards do;
//! up, the note stays on the pressed key and each row above the press
//! presses it a sixth harder (MIDI key pressure, `0xAn`), back to nothing
//! at or below the press row. Letting go lets the pressure go, then the key.

use crossterm::event::MouseEvent;

use super::mouse_drag::{Axis, Grab};
use super::*;
use crate::ui::hit::{KeyRoom, Target};

/// The pitch-bend's centre, the ribbon untouched.
const BEND_CENTRE: i64 = 8_192;

/// Rows above the press that reach full pressure.
const PRESSURE_ROWS: i64 = 6;

impl App {
    /// A press on the ribbon: the reference, at the bend's centre.
    pub(super) fn press_ribbon(&mut self, target: Target, event: &MouseEvent) {
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        let width = self.mouse.hits.at_where(event.column, event.row, |t| t == Target::Ribbon).map_or(1, |(r, _)| r.width);
        self.send_bend(BEND_CENTRE);
        self.take_hold(target, event, (i64::from(width.max(1)), BEND_CENTRE));
    }

    /// The pointer moved with the ribbon held: the bend by how far it has
    /// travelled from the touch, in whole ribbon widths.
    pub(super) fn drag_ribbon(&mut self, grab: &mut Grab) {
        let travel = (f64::from(grab.at.0) - f64::from(grab.pressed.0)) / grab.origin.0 as f64;
        let bend = (BEND_CENTRE as f64 + travel.clamp(-1.0, 1.0) * 8_191.0).round() as i64;
        if bend != grab.moved.0 {
            grab.moved.0 = bend;
            self.send_bend(bend);
            self.flash(format!("ribbon {:+.2} \u{00b7} let go to spring back", travel.clamp(-1.0, 1.0)));
        }
    }

    /// The pointer moved with a key of the face held: across glides, up
    /// presses — whichever the first move was.
    pub(super) fn drag_face_key(&mut self, grab: &mut Grab) {
        let (dx, dy) = (grab.at.0.abs_diff(grab.pressed.0), grab.at.1.abs_diff(grab.pressed.1));
        if grab.axis.is_none() && (dx, dy) != (0, 0) {
            grab.axis = Some(if dy > dx { Axis::Up } else { Axis::Across });
        }
        match grab.axis {
            Some(Axis::Across) => self.drag_keys(grab),
            Some(Axis::Up) => {
                let rows = i64::from(grab.pressed.1) - i64::from(grab.at.1);
                let pressure = (rows.clamp(0, PRESSURE_ROWS) * 127 / PRESSURE_ROWS) as u8;
                if let (Some(note), true) = (grab.sounding, i64::from(pressure) != grab.moved.1) {
                    grab.moved.1 = i64::from(pressure);
                    self.play_live_message([0xA0, note, pressure]);
                    let name = phosphor_app::format::note_name(note);
                    self.flash(format!("{name} after touch {:.0}% \u{00b7} drag up harder, down softer", f32::from(pressure) / 1.27));
                }
            }
            None => {}
        }
    }

    /// The gesture over: the ribbon springs back, a pressed key's pressure
    /// goes before its note does.
    pub(super) fn let_go_cs80(&mut self, grab: &Grab) {
        match grab.target {
            Target::Ribbon => self.send_bend(BEND_CENTRE),
            Target::PianoKey(KeyRoom::Face, _) if grab.moved.1 > 0 => {
                if let Some(note) = grab.sounding {
                    self.play_live_message([0xA0, note, 0]);
                }
            }
            _ => {}
        }
    }

    /// A pitch bend of `value` (0 to 16383) on the selected track.
    fn send_bend(&mut self, value: i64) {
        let value = value.clamp(0, 16_383) as u16;
        self.play_live_message([0xE0, (value & 0x7F) as u8, (value >> 7) as u8]);
    }
}
