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
    /// of the start zone name it — or, on the pad grid, as its three pads;
    /// on the grid, as the one key that plays it — for as long as the
    /// button is held.
    pub(super) fn press_triangle(&mut self, target: Target, event: &MouseEvent) {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if let Some(why) = self.computer_keys_refusal() {
            return self.flash(why);
        }
        let Some(keys) = self.triangle_keys(target) else { return };
        for note in keys.into_iter().flatten() {
            self.play_live_note(note, true);
        }
        let grab = self.take_hold(target, event, (0, 0));
        grab.sounding = keys[0];
        grab.sounding_also = [keys[1], keys[2]];
    }

    /// The keys a triangle's chord is played with: under the open
    /// Tonnetz's split in the simple layout, in the start octave in the
    /// layers, the pads themselves on the pad grid, the key itself on the
    /// grid.
    fn triangle_keys(&self, target: Target) -> Option<[Option<u8>; 3]> {
        use phosphor_core::midi_fx::tonnetz::{lattice::Triad, layer_zone_keys, zone_keys, Mode, TONNETZ_SPLIT_PARAM};
        let index = match target {
            Target::PadTriangle(notes) => return Some(notes.map(Some)),
            Target::GridKey(key) => return Some([Some(key), None, None]),
            Target::Triangle(index) => index,
            _ => return None,
        };
        let slot = self.nav.clip_view.fx.midi_slot?;
        let params = &self.nav.current_track()?.midi_fx.get(slot)?.params;
        let at = |i: usize| params.get(i).map(|v| v.round().clamp(0.0, 127.0) as u8);
        let triad = Triad::from_index(index);
        Some(match crate::state::tonnetz_mode(params) {
            Mode::Simple => {
                let (root, third) = zone_keys(triad, at(TONNETZ_SPLIT_PARAM)?);
                [Some(root), third, None]
            }
            _ => layer_zone_keys(triad).map(Some),
        })
    }

    /// The pointer moved with a triangle held: the triangle it reached
    /// plays instead, so a drag draws a walk.
    pub(super) fn drag_triangles(&mut self, grab: &mut Grab) {
        let triangle = |t: Target| matches!(t, Target::Triangle(_) | Target::PadTriangle(_) | Target::GridKey(_));
        let Some((_, reached)) = self.mouse.hits.at_where(grab.at.0, grab.at.1, triangle) else {
            return;
        };
        if grab.target == reached {
            return;
        }
        let Some(keys) = self.triangle_keys(reached) else { return };
        // The old chord's keys come up before the new ones go down: held
        // together, the zone would name the two chords' keys as one chord.
        let [a, b] = grab.sounding_also;
        for old in [grab.sounding.take(), a, b].into_iter().flatten() {
            self.play_live_note(old, false);
        }
        for note in keys.into_iter().flatten() {
            self.play_live_note(note, true);
        }
        grab.target = reached;
        grab.sounding = keys[0];
        grab.sounding_also = [keys[1], keys[2]];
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
