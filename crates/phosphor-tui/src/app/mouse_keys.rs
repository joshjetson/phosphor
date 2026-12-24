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

    /// A press on a triangle of the Tonnetz: its chord, played as the keys
    /// under the split name it, for as long as the button is held.
    pub(super) fn press_triangle(&mut self, target: Target, event: &MouseEvent, index: u8) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        let Some((root, third)) = self.triangle_keys(index) else { return };
        for note in std::iter::once(root).chain(third) {
            self.play_live_note(note, true);
        }
        let grab = self.take_hold(target, event, (0, 0));
        grab.sounding = Some(root);
        grab.sounding_also = third;
    }

    /// The keys a triangle's chord is played with, by the open Tonnetz's
    /// split.
    fn triangle_keys(&self, index: u8) -> Option<(u8, Option<u8>)> {
        use phosphor_core::midi_fx::tonnetz::{lattice::Triad, zone_keys, TONNETZ_SPLIT_PARAM};
        let slot = self.nav.clip_view.fx.midi_slot?;
        let split = *self.nav.current_track()?.midi_fx.get(slot)?.params.get(TONNETZ_SPLIT_PARAM)?;
        Some(zone_keys(Triad::from_index(index), split.round().clamp(0.0, 127.0) as u8))
    }

    /// The pointer moved with a triangle held: the triangle it reached
    /// plays instead, so a drag draws a walk.
    pub(super) fn drag_triangles(&mut self, grab: &mut Grab) {
        let Some((_, Target::Triangle(index))) =
            self.mouse.hits.at_where(grab.at.0, grab.at.1, |t| matches!(t, Target::Triangle(_)))
        else {
            return;
        };
        if grab.target == Target::Triangle(index) {
            return;
        }
        let Some((root, third)) = self.triangle_keys(index) else { return };
        // The old chord's keys come up before the new ones go down: held
        // together, the zone would name the two chords' keys as one chord.
        for old in [grab.sounding.take(), grab.sounding_also.take()].into_iter().flatten() {
            self.play_live_note(old, false);
        }
        for note in std::iter::once(root).chain(third) {
            self.play_live_note(note, true);
        }
        grab.target = Target::Triangle(index);
        grab.sounding = Some(root);
        grab.sounding_also = third;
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
