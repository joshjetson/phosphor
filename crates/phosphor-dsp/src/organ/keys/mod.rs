//! The keys: which manual a note plays, and which keys are down.
//!
//! One track plays the whole console. Which manual a note lands on is
//! decided as it arrives, from the KEYS control:
//!
//! - `upper`: everything on the upper manual — one keyboard, one organ.
//! - `channels`: MIDI channel 1 the upper manual, 2 the lower, 3 the
//!   pedals, the layout organ software has settled on (setBfree's); any
//!   other channel plays the upper.
//! - `split`: below the split point the lower manual, below the pedal split
//!   the pedals, the rest the upper.
//!
//! Clips keep the notes as played; the routing happens at play time. A
//! note's key is remembered from its note-on, so moving a split while a
//! note is held still lets the right key go.
//!
//! The manuals run C to C over five octaves (C2 to C7) and the pedals C1
//! to C3; a note past either end plays the key an octave or more inside,
//! as the nearest key of the same name, rather than nothing.

pub(crate) mod busses;
pub(crate) mod click;
pub(crate) mod contacts;

use busses::Busses;
use click::Click;
use contacts::{BUSSES, MANUAL_KEYS, PEDAL_KEYS};

/// The three keyboards of the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manual {
    Upper,
    Lower,
    Pedal,
}

/// The KEYS control's three positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeysMode {
    Upper,
    Channels,
    Split,
}

/// How this block's notes are routed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Routing {
    pub mode: KeysMode,
    /// The lowest note the upper manual takes in split mode.
    pub split: u8,
    /// The lowest note the lower manual takes in split mode.
    pub pedal_split: u8,
}

/// One key of the console: a manual and its key number, 1 up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key {
    pub manual: Manual,
    pub number: u8,
}

/// The MIDI notes of the bottom C of a manual (C2) and of the pedals (C1).
const MANUAL_BOTTOM: i32 = 36;
const PEDAL_BOTTOM: i32 = 24;

/// The key `note` plays on a keyboard of `keys` keys from `bottom`, moved by
/// octaves inside it when it falls off either end.
fn key_number(note: u8, bottom: i32, keys: usize) -> u8 {
    let mut key = i32::from(note) - bottom + 1;
    while key < 1 {
        key += 12;
    }
    while key > keys as i32 {
        key -= 12;
    }
    key as u8
}

impl Routing {
    /// The key a note on `channel` plays.
    #[must_use]
    pub(crate) fn key(self, channel: u8, note: u8) -> Key {
        let manual = match self.mode {
            KeysMode::Upper => Manual::Upper,
            KeysMode::Channels => match channel {
                1 => Manual::Lower,
                2 => Manual::Pedal,
                _ => Manual::Upper,
            },
            KeysMode::Split if note >= self.split => Manual::Upper,
            KeysMode::Split if note >= self.pedal_split => Manual::Lower,
            KeysMode::Split => Manual::Pedal,
        };
        let number = match manual {
            Manual::Pedal => key_number(note, PEDAL_BOTTOM, PEDAL_KEYS),
            Manual::Upper | Manual::Lower => key_number(note, MANUAL_BOTTOM, MANUAL_KEYS),
        };
        Key { manual, number }
    }
}

/// `key` goes down (`down`) or comes up at `velocity`: its contacts, onto
/// `wheels`, close or open on its manual's busbars, and each one bounces
/// through the click as it moves. For an upper key, `percussion` is the
/// percussion's source busbar, which the caller has already moved: the
/// same contacts feed it, so its signal arrives and leaves with them
/// rather than in one sample.
pub(crate) fn move_key<const B: usize>(
    busses: &mut Busses<B>,
    percussion: Option<&Busses<BUSSES>>,
    click: &mut Click,
    key: Key,
    wheels: &[u8; B],
    down: bool,
    velocity: u8,
) {
    if down {
        busses.press(wheels);
    } else {
        busses.release(wheels);
    }
    let wheel = |bus: usize| usize::from(wheels[bus]);
    click.key(
        key,
        wheels,
        |bus| busses.contact_gain(bus, wheel(bus)),
        |bus| percussion.map_or(0.0, |source| source.contact_gain(bus, wheel(bus))),
        down,
        velocity,
    );
}

/// Which keys are down, and which note holds each.
pub(crate) struct Keyboard {
    /// The key each sounding note pressed, by channel and note.
    by_note: [[Option<Key>; 128]; 16],
    /// How many sounding notes hold each key down, by manual and key: two
    /// notes an octave past the end can land on one key.
    down: [[u8; MANUAL_KEYS + 1]; 3],
    /// How many keys of each manual are down: the percussion strikes only
    /// from every upper key up.
    held: [usize; 3],
}

impl Keyboard {
    pub(crate) fn new() -> Self {
        Self { by_note: [[None; 128]; 16], down: [[0; MANUAL_KEYS + 1]; 3], held: [0; 3] }
    }

    /// Whether every key of every manual is up.
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.held == [0; 3]
    }

    /// How many keys of `manual` are down.
    #[must_use]
    pub(crate) fn held(&self, manual: Manual) -> usize {
        self.held[manual as usize]
    }

    /// A note-on. The key it presses, when that key was up until now; a
    /// note already sounding, or a key another note already holds, presses
    /// nothing new.
    pub(crate) fn note_on(&mut self, routing: Routing, channel: u8, note: u8) -> Option<Key> {
        let slot = &mut self.by_note[usize::from(channel & 0x0F)][usize::from(note & 0x7F)];
        if slot.is_some() {
            return None;
        }
        let key = routing.key(channel & 0x0F, note & 0x7F);
        *slot = Some(key);
        let count = &mut self.down[key.manual as usize][usize::from(key.number)];
        *count += 1;
        let pressed = *count == 1;
        if pressed {
            self.held[key.manual as usize] += 1;
        }
        pressed.then_some(key)
    }

    /// A note-off. The key it lets go, when no other note still holds it.
    pub(crate) fn note_off(&mut self, channel: u8, note: u8) -> Option<Key> {
        let key = self.by_note[usize::from(channel & 0x0F)][usize::from(note & 0x7F)].take()?;
        let count = &mut self.down[key.manual as usize][usize::from(key.number)];
        *count -= 1;
        let released = *count == 0;
        if released {
            self.held[key.manual as usize] -= 1;
        }
        released.then_some(key)
    }

    /// Every key up.
    pub(crate) fn clear(&mut self) {
        *self = Self::new();
    }
}
