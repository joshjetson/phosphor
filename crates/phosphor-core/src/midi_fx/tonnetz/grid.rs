//! The grid: every key a chord of its own, the keyboard laid over a patch
//! of the lattice.
//!
//! Along a row of the lattice the triangles run major, minor, major …,
//! each sharing a side with the next — C, Em, G, Bm, D … — so two keys
//! side by side share two notes and sliding along the keys moves one voice
//! at a time. Each octave of the keyboard is twelve of those triangles,
//! and the octave above is the row above, a major third up: the key that
//! plays C in one octave plays E an octave up and Ab the octave after, and
//! three octaves up it is C again. Three rows hold all 24 triads, so an
//! 88's seven rows hold each two or three times, in different registers.
//!
//! The start knob is the key chord, and it sits on F4 — a white key in the
//! middle of an octave — so with start on C the C4 octave reads Gm Bb Dm F
//! Am **C** Em G Bm D F#m A: the key's six chords round F4, the flat side's
//! neighbours below them and the sharp side's above.
//!
//! The register is the key's: the chord's root sits in the struck key's
//! octave and is voiced up from there, so C1's keys sound low and C7's
//! high. The keys knob says how keys held together play:
//!
//! - **one** (the default): the newest key's chord sounds. While the keys
//!   overlap it is voice-led from the last, round the new key's octave
//!   (see [`band`]), the notes the two share held; struck fresh it sounds in
//!   root position. Letting it go goes back to the newest key still down —
//!   a mono synth's last-note rule — and latch keeps the last ringing.
//! - **stack**: every key held sounds its own chord in root position, all
//!   at once. A pitch two chords share sounds once, counted by the keys
//!   that need it, so letting one key go never cuts a note another still
//!   holds.
//!
//! Fixed arrays over the 128 keys and walks over the keys held: fit for
//! the audio thread.

use phosphor_plugin::MidiEvent;

use super::lattice::{Cell, Triad};
use super::colour::Colour;
use super::voice::stacked;
use super::{newest, Bass, Mode, Tonnetz, CEILING, MIN_RANGE};

/// The key of every octave the start chord's column is: F.
pub const ANCHOR: u8 = 5;

/// The octave whose row the start chord is on, C4's.
pub const HOME_OCTAVE: i32 = 4;

/// How the keys held together play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    One,
    Stack,
}

/// A triad's place along the row of triangles through C, in triangles:
/// the majors on the even places, a fifth apart, and each minor between
/// the two majors it shares a side with — Em between C and G.
#[must_use]
pub const fn strip_place(t: Triad) -> i32 {
    // Seven fifths up is a semitone up, so the major on root r is 7r
    // fifths along; a minor sits after the major a major third under it.
    let major = if t.minor { (t.root as i32 + 8) % 12 } else { t.root as i32 };
    2 * (7 * major % 12) + t.minor as i32
}

/// The octave a key is in, C4 = 4: its row.
#[must_use]
pub const fn octave(key: u8) -> i32 {
    key as i32 / 12 - 1
}

/// The place along a row of its octave's C, with `start` on F.
const fn first_place(start: Triad) -> i32 {
    strip_place(start) - ANCHOR as i32
}

/// The triangle `key` plays, `start` on F4: its octave's row of the
/// lattice, its place along it.
#[must_use]
pub const fn cell_of(key: u8, start: Triad) -> Cell {
    let t = first_place(start) + (key % 12) as i32;
    Cell { x: t.div_euclid(2), y: octave(key) - HOME_OCTAVE, up: t.rem_euclid(2) == 0 }
}

/// The chord `key` plays.
#[must_use]
pub const fn chord_of(key: u8, start: Triad) -> Triad {
    cell_of(key, start).triad()
}

/// The key that plays `cell`, if one does.
#[must_use]
pub fn key_of(cell: Cell, start: Triad) -> Option<u8> {
    let pc = 2 * cell.x + i32::from(!cell.up) - first_place(start);
    let key = (cell.y + HOME_OCTAVE + 1) * 12 + pc;
    ((0..12).contains(&pc) && (0..128).contains(&key)).then_some(key as u8)
}

/// Where a key's chord may be led to: from a fourth under its octave's C
/// to an octave and a half over it — room for every voicing (see
/// [`MIN_RANGE`]), and for a voice to step down under the C, so C to Em
/// moves the C down to B rather than the whole chord up. Never over C8:
/// the top octaves' band stops there and reaches down to keep its room.
#[must_use]
pub fn band(key: u8) -> (u8, u8) {
    let c = key - key % 12;
    // Not under C1 from a key at or over it: lower is mud.
    let low = if c >= FLOOR { c.saturating_sub(BELOW).max(FLOOR) } else { c.saturating_sub(BELOW) };
    let high = c.saturating_add(MIN_RANGE).min(CEILING);
    (low.min(high - MIN_RANGE), high)
}

/// How far under its octave's C a led chord may reach.
const BELOW: u8 = 5;

/// C1: no voice is led under it from a key in its octave or higher, and
/// no bass sounds under it at all — it would be mud, so it is left out.
/// A key under C1 still plays its chord where it is asked.
pub const FLOOR: u8 = 24;

/// The root of `t` in `key`'s octave.
const fn root_pitch(key: u8, t: Triad) -> u8 {
    key - key % 12 + t.root
}

/// The pitches the keys down sound, each counted by the keys that need
/// it: a pitch sounds while any key holds it.
#[derive(Debug, Clone)]
pub(super) struct Book {
    count: [u8; 128],
    union: u128,
    /// What each key down added.
    notes: [u128; 128],
}

impl Default for Book {
    fn default() -> Self {
        Self { count: [0; 128], union: 0, notes: [0; 128] }
    }
}

impl Book {
    /// Every pitch some key holds.
    pub(super) fn union(&self) -> u128 {
        self.union
    }

    /// What `key` holds.
    fn of(&self, key: u8) -> u128 {
        self.notes[usize::from(key & 0x7F)]
    }

    /// `key` holds `notes`, in place of whatever it held.
    fn add(&mut self, key: u8, notes: u128) {
        self.remove(key);
        self.notes[usize::from(key & 0x7F)] = notes;
        let mut set = notes;
        while set != 0 {
            let p = set.trailing_zeros() as usize;
            set &= set - 1;
            self.count[p] = self.count[p].saturating_add(1);
            self.union |= 1 << p;
        }
    }

    /// `key` lets go: each of its pitches counted down, those no other key
    /// holds gone.
    fn remove(&mut self, key: u8) {
        let mut set = std::mem::take(&mut self.notes[usize::from(key & 0x7F)]);
        while set != 0 {
            let p = set.trailing_zeros() as usize;
            set &= set - 1;
            self.count[p] = self.count[p].saturating_sub(1);
            if self.count[p] == 0 {
                self.union &= !(1 << p);
            }
        }
    }

    pub(super) fn clear(&mut self) {
        self.count = [0; 128];
        self.notes = [0; 128];
        self.union = 0;
    }
}

/// What each of the grid's keys down is doing: when it went down, how
/// hard, the chord it struck, and the stack's book.
#[derive(Debug, Clone)]
pub(super) struct GridHands {
    pub(super) book: Book,
    at: [u32; 128],
    presses: u32,
    velocity: [u8; 128],
    /// The chord each key struck, kept so a knob turned since — the start
    /// moving the grid — never changes what a key already holds.
    chord: [Triad; 128],
    /// The key struck last — in one, the key whose chord is sounding.
    pub(super) key: Option<u8>,
}

impl Default for GridHands {
    fn default() -> Self {
        Self {
            book: Book::default(),
            at: [0; 128],
            presses: 0,
            velocity: [0; 128],
            chord: [Triad::C; 128],
            key: None,
        }
    }
}

impl GridHands {
    fn down(&mut self, key: u8, velocity: u8, chord: Triad) {
        let k = usize::from(key & 0x7F);
        self.presses = self.presses.wrapping_add(1);
        self.at[k] = self.presses;
        self.velocity[k] = velocity;
        self.chord[k] = chord;
    }

    /// The newest of `keys` down.
    fn newest(&self, keys: u128) -> Option<u8> {
        newest(keys, |k| self.at[usize::from(k)])
    }
}

impl Tonnetz {
    /// A grid key's on: its chord, alone in one, beside the others in
    /// stack.
    pub(super) fn press_grid(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        let chord = chord_of(key, self.start);
        self.held |= 1 << key;
        self.fingers.down(key, ev.data2, chord);
        self.walk.go(chord);
        self.colour = Colour::Plain;
        self.velocity = ev.data2;
        self.fingers.key = Some(key);
        if self.keys == Keys::One {
            return self.sound_key(key, ev.sample_offset, out);
        }
        let notes = self.stack_notes(key, chord);
        self.moved = notes & !self.fingers.book.union();
        self.fingers.book.add(key, notes);
        self.chord_live = true;
        self.sound(ev.sample_offset, false, out);
    }

    /// One: `key`'s chord sounds — led from the chord sounding while the
    /// keys overlap, in root position in the key's octave struck fresh.
    /// `key` is the one the hands last struck or came back to.
    fn sound_key(&mut self, key: u8, offset: u32, out: &mut Vec<MidiEvent>) {
        let legato = self.chord_live && self.sounding != 0;
        if legato {
            // The range is the key's band (see `range`).
            self.revoice_silently();
        } else {
            let (tones, n) = self.tones();
            let next = stacked(&tones[..n], root_pitch(key, self.walk.chord), self.spread_now(), CEILING);
            self.settle(next);
        }
        self.chord_live = true;
        self.sound(offset, false, out);
    }

    /// The notes `key` holds in a stack: `chord` in root position in its
    /// octave, in the chord knob's colour, the bass an octave under its
    /// root when the bass knob asks for one.
    fn stack_notes(&self, key: u8, chord: Triad) -> u128 {
        let (tones, n) = self.tones_of(chord);
        let v = stacked(&tones[..n], root_pitch(key, chord), self.spread_now(), CEILING);
        let bass = match self.bass_now() {
            Bass::Off => None,
            Bass::Root | Bass::Lowest => v.lowest().and_then(|n| n.checked_sub(12)).filter(|&b| b >= self.bass_floor()),
        };
        v.keys() | bass.map_or(0, |b| 1 << b)
    }

    /// A grid key's off. Stack: its chord goes, the pitches another key
    /// holds staying. One: the key sounding hands back to the newest still
    /// down, voice-led; the last let go stops the chord unless latched. A
    /// key behind the one sounding, or one held through a stop, changes
    /// nothing.
    pub(super) fn lift_grid(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        self.held &= !(1u128 << key);
        if self.keys == Keys::Stack {
            self.fingers.book.remove(key);
            self.chord_live = self.fingers.book.union() != 0;
            self.moved = 0;
        } else if self.fingers.key == Some(key) && self.chord_live {
            match self.fingers.newest(self.held) {
                Some(back) => {
                    self.fingers.key = Some(back);
                    self.walk.go(self.fingers.chord[usize::from(back)]);
                    self.velocity = self.fingers.velocity[usize::from(back)];
                    return self.sound_key(back, ev.sample_offset, out);
                }
                None if self.latched() => return,
                None => self.chord_live = false,
            }
        } else {
            return;
        }
        self.sound(ev.sample_offset, false, out);
    }

    /// A knob that shapes a chord turned on a stacked grid: every key held
    /// voiced again in the chord it struck. Keys a stop let go stay quiet.
    /// A walk over the keys held.
    pub(super) fn restack(&mut self) {
        let mut keys = self.held;
        while keys != 0 {
            let key = keys.trailing_zeros() as u8;
            keys &= keys - 1;
            if self.fingers.book.of(key) != 0 {
                let notes = self.stack_notes(key, self.fingers.chord[usize::from(key)]);
                self.fingers.book.add(key, notes);
            }
        }
    }

    /// The lowest note a bass may sound: C1 on the grid, any elsewhere —
    /// the other modes' range knobs keep their bass where it always was.
    pub(super) fn bass_floor(&self) -> u8 {
        if self.mode == Mode::Grid { FLOOR } else { 0 }
    }

    /// A play, a lap or a clip beginning, on the grid: with no key down,
    /// whatever latch kept goes and the walk goes home, so the next chord
    /// is struck fresh — as from a fresh device, which is what an export
    /// starts with. Keys held ring on as they are.
    pub(super) fn restart_grid(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        if self.held == 0 {
            self.silence(offset, out);
            self.go_home();
        }
    }
}
