//! The host's routing: which layers each played event reaches, written
//! into each patch's event list on that layer's channel.
//!
//! Constant time a note: one lookup in the key table, then at most
//! [`MAX_LAYERS`] velocity compares; a release walks the same few layers
//! of both patches. The key table is worked out again only when a zone's
//! edge or a mute changes.

use phosphor_plugin::MidiEvent;

use super::fields::{self, Field};
use super::host::DreamHost;
use super::MAX_LAYERS;

/// The current patch's slot; the slots after it hold the patches before,
/// newest first, ringing out.
pub(super) const NOW: usize = 0;

/// How many patches sound at once: the current one and three ringing out,
/// so three quick switches never cut a tail (see `host`).
pub(super) const SLOTS: usize = 4;

/// What a layer's zone decodes to, kept as whole numbers so a note never
/// pays for a decode.
#[derive(Debug, Clone, Copy)]
pub(super) struct Zone {
    low: u8,
    high: u8,
    shift: i32,
    vel_low: u8,
    vel_high: u8,
    pedal: bool,
    muted: bool,
    /// Whether the layer holds its notes after the keys let go (see
    /// `hold`).
    pub(super) hold: bool,
}

impl Default for Zone {
    fn default() -> Self {
        Self { low: 0, high: 127, shift: 0, vel_low: 1, vel_high: 127, pedal: true, muted: false, hold: false }
    }
}

/// The controllers a new patch is told on arrival, so nothing jumps: the
/// wheel, expression, the pedal and the bend, as last played.
#[derive(Debug, Clone, Copy)]
pub(super) struct Controls {
    modulation: u8,
    expression: u8,
    pub(super) pedal: u8,
    bend: (u8, u8),
}

impl Default for Controls {
    fn default() -> Self {
        Self { modulation: 0, expression: 127, pedal: 0, bend: (0, 64) }
    }
}

impl DreamHost {
    /// Layer `layer`'s zone, read again from the parameters.
    pub(super) fn decode(&mut self, layer: usize) {
        let v = |field: Field| field.decode(self.params[fields::index(layer, field)]);
        let byte = |field: Field| u8::try_from(v(field)).unwrap_or(0);
        self.zones[layer] = Zone {
            low: byte(Field::Low),
            high: byte(Field::High),
            shift: v(Field::Shift),
            vel_low: byte(Field::VelLow),
            vel_high: byte(Field::VelHigh),
            pedal: v(Field::Pedal) != 0,
            muted: v(Field::Mute) != 0,
            hold: self.params[fields::hold(layer)] >= 0.5,
        };
    }

    /// The key table, again. 128 × [`MAX_LAYERS`] steps, run when a zone's
    /// edge or a mute changes — a turn of a control, never a note.
    pub(super) fn rezone(&mut self) {
        for (note, mask) in self.keys.iter_mut().enumerate() {
            *mask = 0;
            for (layer, zone) in self.zones.iter().enumerate() {
                let note = note as u8;
                if !zone.muted && zone.low <= note && note <= zone.high {
                    *mask |= 1 << layer;
                }
            }
        }
    }

    pub(super) fn push(&mut self, patch: usize, layer: usize, ev: &MidiEvent, status: u8, data1: u8, data2: u8) {
        let list = &mut self.events[patch];
        if list.len() < list.capacity() {
            list.push(MidiEvent { sample_offset: ev.sample_offset, status: status | layer as u8, data1, data2 });
        }
    }

    /// End key `key` wherever it was sent, in every patch sounding — but
    /// on a layer of the current patch that holds, where its note stays,
    /// latched (see `hold`).
    fn let_go(&mut self, ev: &MidiEvent, key: usize, velocity: u8) {
        let bit = 1u128 << key;
        for patch in 0..SLOTS {
            for layer in 0..MAX_LAYERS {
                self.down[patch][layer] &= !bit;
                if patch == NOW && self.holds(layer) {
                    continue;
                }
                self.end(ev, patch, key, layer, velocity);
            }
        }
    }

    fn press(&mut self, ev: &MidiEvent, key: usize, velocity: u8) {
        let mask = self.keys[key];
        for layer in 0..MAX_LAYERS {
            let zone = self.zones[layer];
            if mask & (1 << layer) == 0 || velocity < zone.vel_low || velocity > zone.vel_high {
                continue;
            }
            let Ok(note) = u8::try_from(key as i32 + zone.shift) else { continue };
            if note > 127 {
                continue;
            }
            // The first key of a new chord on a held layer: the chord
            // held before lets go, and this one takes its place.
            if zone.hold && self.down[NOW][layer] == 0 {
                self.release_latched(ev, NOW, layer);
            }
            // A key pressed again before its release ends the first note,
            // so nothing is left hanging on the instrument.
            let before = std::mem::replace(&mut self.held[NOW][key][layer], note + 1);
            if before != 0 {
                self.push(NOW, layer, ev, 0x80, before - 1, 0);
            } else {
                self.held_count[NOW] += 1;
            }
            self.sounding[NOW][layer] |= 1u128 << key;
            self.down[NOW][layer] |= 1u128 << key;
            self.push(NOW, layer, ev, 0x90, note, velocity);
        }
    }

    /// Hand one played event to the layers it is for.
    pub(super) fn route(&mut self, ev: &MidiEvent) {
        let (kind, d1, d2) = (ev.status & 0xF0, ev.data1 & 0x7F, ev.data2 & 0x7F);
        match kind {
            0x90 if d2 > 0 => self.press(ev, usize::from(d1), d2),
            0x80 | 0x90 => self.let_go(ev, usize::from(d1), d2),
            // Pressure on one key follows that key's own notes.
            0xA0 => {
                for layer in 0..MAX_LAYERS {
                    let sent = self.held[NOW][usize::from(d1)][layer];
                    if sent != 0 {
                        self.push(NOW, layer, ev, 0xA0, sent - 1, d2);
                    }
                }
            }
            0xB0 if d1 == 64 => {
                self.controls.pedal = d2;
                for layer in 0..MAX_LAYERS {
                    // A held layer is held already: the pedal is not its.
                    if self.zones[layer].pedal && !self.holds(layer) {
                        self.push(NOW, layer, ev, 0xB0, 64, d2);
                    }
                    // The patches ringing out only ever hear the pedal let
                    // go, so the notes they hold end when it is lifted.
                    if d2 < 64 {
                        for patch in 1..SLOTS {
                            self.push(patch, layer, ev, 0xB0, 64, d2);
                        }
                    }
                }
            }
            // Bank select is the Dream Synth's own, as a program change is:
            // a hardware layer is sent its own bank when its patch is built,
            // never the controller's.
            0xB0 if d1 == 0 || d1 == 32 => {}
            // All sound off and all notes off reach everything held.
            0xB0 if d1 == 120 || d1 == 123 => {
                self.forget_held();
                for patch in 0..SLOTS {
                    for layer in 0..MAX_LAYERS {
                        self.push(patch, layer, ev, 0xB0, d1, d2);
                    }
                }
            }
            0xB0 | 0xD0 | 0xE0 => {
                match (kind, d1) {
                    (0xB0, 1) => self.controls.modulation = d2,
                    (0xB0, 11) => self.controls.expression = d2,
                    (0xE0, _) => self.controls.bend = (d1, d2),
                    _ => {}
                }
                for layer in 0..MAX_LAYERS {
                    self.push(NOW, layer, ev, kind, d1, d2);
                }
            }
            // A program change picks a patch, which is the front end's to
            // do; anything else is not a layer's.
            _ => {}
        }
    }

    /// The controllers as last played, to a patch that has just arrived —
    /// only those moved off where an instrument starts, so a hardware synth
    /// is not sent a wheel nobody touched every time its patch is built.
    pub(super) fn tell(&mut self) {
        let at = MidiEvent { sample_offset: 0, status: 0, data1: 0, data2: 0 };
        let (c, rest) = (self.controls, Controls::default());
        for layer in 0..MAX_LAYERS {
            if c.modulation != rest.modulation {
                self.push(NOW, layer, &at, 0xB0, 1, c.modulation);
            }
            if c.expression != rest.expression {
                self.push(NOW, layer, &at, 0xB0, 11, c.expression);
            }
            if c.bend != rest.bend {
                self.push(NOW, layer, &at, 0xE0, c.bend.0, c.bend.1);
            }
            if self.zones[layer].pedal && !self.holds(layer) && c.pedal >= 64 {
                self.push(NOW, layer, &at, 0xB0, 64, c.pedal);
            }
        }
    }

    pub(super) fn forget_held(&mut self) {
        self.held = [[[0; MAX_LAYERS]; 128]; SLOTS];
        self.held_count = [0; SLOTS];
        self.sounding = [[0; MAX_LAYERS]; SLOTS];
        self.down = [[0; MAX_LAYERS]; SLOTS];
        self.unlatch = [0; SLOTS];
    }
}
