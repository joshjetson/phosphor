//! The Tonnetz: a chord that walks the tone network, one key a move.
//!
//! The device holds a chord — a triangle of the lattice (see [`lattice`])
//! — and keys move it. Four ways to play, by the mode knob:
//!
//! - **layers**, the whole keyboard: each octave is a layer of moves (see
//!   [`layers`]) — a bass under the chord, the start chord, the single
//!   moves, two-step moves, named moves, moves with colour, the voicing —
//!   and inside every octave the keys read the same way left to right.
//! - **simple**, the first layout: below the split the lowest key names a
//!   chord to jump to, the chordulator's way; above it every octave plays
//!   the single moves (see [`walk`]).
//! - **pads**, a pad grid laid on the lattice itself (see [`pads`]): one
//!   pad a note, three pads that touch a triad.
//! - **grid**, every key a chord of its own (see [`grid`]): each octave a
//!   row of the lattice, the register the key's, one chord at a time or
//!   every key held stacked.
//!
//! Each new chord is voice-led from the last (see [`voice`]): the voicing
//! that moves the hand least, inside the range, so a move along the
//! lattice sounds as one or two voices sliding while the rest hold.
//!
//! A key struck again, by the repeat knob: on walk a move moves again
//! from where it took you; on stay the key that made the last move plays
//! that chord again, struck afresh, and only another key moves on — so a
//! key pressed twice sounds the same. Back and the cycles' keys go on
//! either way, which is what they are for.
//!
//! Keys of the start zone struck at one sample name one chord together; a
//! new zone key within [`super::CATCH_MS`] of the first, while a key of it
//! is down, amends that chord. A lone key sounds its root and fifth at
//! once and holds its third back until the catch runs out, so a minor
//! chord rolled in never sounds a major third on the way. Every key is
//! taken at its own moment, so
//! the block size and the sample rate never change what is heard, and a
//! key struck again is always a press of its own.
//!
//! The chord sounds while any key the device took is down. Notes two
//! chords share are tied — only the voices that change strike again, at
//! the new key's velocity — and the stay key strikes the whole chord
//! afresh. Letting go of the last key releases it; latch keeps it ringing
//! until the next key moves it, or until it is stopped. Everything else —
//! the sustain pedal, the wheels, aftertouch on the keys it did not take —
//! passes through.
//!
//! Every play, every lap of a loop and every clip starts again from the
//! start chord, with the voicing keys' changes and the pads' scroll put
//! back, so a clip plays the same chords wherever it is heard from, a
//! print is what playback plays, and an export is what playback was. A
//! chord ringing at that moment, held or latched, rings on as the start
//! chord — except on the grid, whose keys hold chords of their own: there
//! keys held ring on as they are, and a chord only latch kept goes. While
//! the transport is stopped, the walk goes wherever the hands take it.
//!
//! Everything runs on the audio thread: fixed arrays, bitsets of the 128
//! keys, and a few dozen candidate voicings on a chord change — about a
//! hundred for the biggest chord in the widest range.

use phosphor_plugin::MidiEvent;

use super::book::{is_off, is_on, push};
use super::{catch_samples, HandKeys, Heard, MidiEffect, MidiFxContext, MidiFxCue, SEEN_WORDS};
use crate::chord_vocab::QUALITIES;
use crate::fx::FxParamInfo;

pub mod colour;
pub mod grid;
mod hands;
pub mod lattice;
pub mod layers;
pub mod pads;
mod params;
mod played;
mod sound;
pub mod voice;
pub mod walk;

pub use hands::{layer_zone_keys, zone_keys};
pub use params::*;
pub use played::Played;

use colour::Colour;
use grid::{GridHands, Keys};
use lattice::Triad;
use layers::Layer;
use pads::Grid;
use voice::{Spread, Voicing};
use walk::Walk;

/// How far the voicing keys can move the range: three octaves each way.
const MAX_OCTAVES: i8 = 3;

/// C8, the top of an 88: no chord is voiced over it — higher is shrill,
/// and most instruments stop there. A low key's floor is
/// [`grid::FLOOR`].
pub const CEILING: u8 = 108;

/// Every key of each pitch class, C's first: a table, so the keys of one
/// are a read.
const PC_KEYS: [u128; 12] = {
    let mut keys = [0u128; 12];
    let mut k = 0;
    while k < 128 {
        keys[k % 12] |= 1 << k;
        k += 1;
    }
    keys
};

/// The keys of every pitch class in `pcs` (bit 0 = C): twelve reads.
fn keys_of(pcs: u16) -> u128 {
    (0..12).filter(|pc| pcs & 1 << pc != 0).fold(0, |keys, pc| keys | PC_KEYS[pc])
}

/// Middle C: on stay, a pad struck with every pad up sounds in the octave
/// from here.
const FRESH_C: u8 = 60;

/// The keys under C2, where the bass layer lives.
const BASS_KEYS: usize = 36;

/// How the keys are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Simple,
    Layers,
    Pads,
    Grid,
}

impl Mode {
    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Simple,
            1 => Self::Layers,
            2 => Self::Pads,
            _ => Self::Grid,
        }
    }
}

/// What a key struck again does, on the keyboard's modes and the pads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Repeat {
    /// A move again moves again from where it took you, and a pad is
    /// voiced from where the hand was: the way the keys always went.
    Walk,
    /// A move again plays the chord it took you to, struck again — only
    /// another key moves on — and a pad struck with every pad up sounds
    /// in the octave from middle C, the same every time.
    Stay,
}

/// How the bass is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bass {
    Off,
    /// The chord's root under the range, at whichever octave is nearest the
    /// last bass note.
    Root,
    /// The voicing's lowest note an octave down: inversions, and the slash
    /// chords they make.
    Lowest,
}

impl Bass {
    const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Off,
            1 => Self::Root,
            _ => Self::Lowest,
        }
    }

    const fn next(self) -> Self {
        match self {
            Self::Off => Self::Root,
            Self::Root => Self::Lowest,
            Self::Lowest => Self::Off,
        }
    }
}

/// What the voicing keys changed, over the knobs: play state, never saved,
/// put back where play starts and by home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Overlay {
    /// Octaves the range is moved.
    octaves: i8,
    spread: Option<Spread>,
    bass: Option<Bass>,
    /// The chord knob's colour turned off — or, on a triad knob, the
    /// sevenths on.
    flip: bool,
    latch: Option<bool>,
}

/// The device.
pub struct Tonnetz {
    mode: Mode,
    split: u8,
    start: Triad,
    low: u8,
    high: u8,
    spread: Spread,
    bass: Bass,
    /// The chord knob: the colour every chord landing plainly sounds in.
    knob_colour: Colour,
    latch: bool,
    /// How much of the trail the panel draws. Kept here only so the knob
    /// reads back like every other; the walk always remembers its eight.
    trail: u8,
    /// The pad layout: which note is which pad.
    grid: Grid,
    first: u8,
    /// The grid's keys knob, and what each of its keys down is sounding.
    keys: Keys,
    repeat: Repeat,
    /// The move key that took the walk to the chord in force, by its
    /// layer and pitch class — in the simple layout every octave is the
    /// one layer of moves: on stay, that key again strikes the chord
    /// again. Cleared by every other way the chord changes.
    last_move: Option<(Layer, u8)>,
    fingers: GridHands,
    walk: Walk,
    /// The colour the chord in force landed with: a key's own, or plain
    /// for the chord knob's (see `colour_now`).
    colour: Colour,
    overlay: Overlay,
    /// The voicing, kept while silent so the next chord is led from it.
    voicing: Voicing,
    bass_note: Option<u8>,
    /// Whether the chord is sounding, rather than nothing or a bass note
    /// alone.
    chord_live: bool,
    /// The pitches the instrument has been given ons for.
    sounding: u128,
    /// The notes the last change struck that the chord before did not
    /// hold — what the panel lights as moved.
    moved: u128,
    /// The keys down that the device took; the start zone's among them,
    /// and the bass layer's.
    held: u128,
    zone: u128,
    bass_keys: u128,
    /// When each bass key went down, by a count of bass presses: the
    /// newest held one is heard, a mono synth's last-note rule, so letting
    /// it go hands the bass back to the one still held.
    bass_at: [u32; BASS_KEYS],
    bass_count: u32,
    /// The voicing keys down: taken and done, their offs eaten.
    swallow: u128,
    /// The pitch class each pad down plays, and the classes the pads in
    /// force hold.
    pad_pc: [u8; 128],
    set: u16,
    /// Where the arrows have scrolled the pads: semitones added to the
    /// start chord's root at the bottom-left pad.
    scroll: u8,
    /// The layer of moves the last move key played was on, for the panel.
    layer: Layer,
    /// The last velocity struck, for a re-voice under a held chord.
    velocity: u8,
    /// A knob that shapes the voicing moved: the next block re-voices what
    /// is sounding, ties kept.
    revoice: bool,
    /// Latch came off with no key down: the next block releases.
    release: bool,
    /// The mode changed: the next block lets go of everything, through
    /// the chain.
    switched: bool,
    /// The transport at the last block, to hear a play start or a wrap.
    playing: bool,
    last_tick: i64,
    /// Samples since the device started, at the start of the block.
    clock: u64,
    /// [`super::CATCH_MS`] in samples: how far apart the keys of one chord
    /// struck in the zone may land and still name it once.
    catch: u64,
    /// When the zone last named a chord: a key landing with that one
    /// amends the chord instead of stepping again.
    zone_at: Option<u64>,
    /// Whether the zone's last chord was a step on the trail, rather than
    /// the chord already in force named again — only a step is amended.
    zone_stepped: bool,
    /// The keys that named the zone's last chord: one struck again is a
    /// press of its own, never an amendment.
    caught: u128,
    /// A lone zone key names a major chord a second key may yet make
    /// minor: until the catch runs out, the tones the two would not share
    /// — the third, and what the chord knob builds on it — are held back,
    /// and only the root and fifth sound. The pitch classes held back, and
    /// the sample the catch runs out at.
    held_back: u16,
    deadline: Option<u64>,
    /// A cue from the panel, acted on at the start of the next block so its
    /// offs go out through the chain.
    cue: Option<MidiFxCue>,
}

impl Default for Tonnetz {
    fn default() -> Self {
        Self::new()
    }
}

impl Tonnetz {
    /// A fresh device at its defaults. Builds the chord-shape table now,
    /// off the audio thread, so the zone's recognition there is a table
    /// read.
    #[must_use]
    pub fn new() -> Self {
        crate::chord_vocab::warm_shapes();
        let mut device = Self {
            mode: Mode::Layers,
            split: 60,
            start: Triad::C,
            low: 53,
            high: 77,
            spread: Spread::Close,
            bass: Bass::Off,
            knob_colour: Colour::Plain,
            latch: false,
            trail: 4,
            grid: Grid::Launchpad,
            first: 36,
            keys: Keys::One,
            repeat: Repeat::Stay,
            last_move: None,
            fingers: GridHands::default(),
            walk: Walk::at(Triad::C),
            colour: Colour::Plain,
            overlay: Overlay::default(),
            voicing: Voicing::default(),
            bass_note: None,
            chord_live: false,
            sounding: 0,
            moved: 0,
            held: 0,
            zone: 0,
            bass_keys: 0,
            bass_at: [0; BASS_KEYS],
            bass_count: 0,
            swallow: 0,
            pad_pc: [0; 128],
            set: 0,
            scroll: 0,
            layer: Layer::Single,
            velocity: 100,
            revoice: false,
            release: false,
            switched: false,
            playing: false,
            last_tick: 0,
            clock: 0,
            catch: catch_samples(48_000.0),
            zone_at: None,
            zone_stepped: false,
            caught: 0,
            held_back: 0,
            deadline: None,
            cue: None,
        };
        device.go_home();
        device
    }

    /// Where the walk is.
    #[must_use]
    pub fn walk(&self) -> &Walk {
        &self.walk
    }

    /// Latch, as the knob or the voicing keys have it — never on a stacked
    /// grid, where each key's chord is its own.
    fn latched(&self) -> bool {
        !self.stacking() && self.overlay.latch.unwrap_or(self.latch)
    }

    /// Whether every key held sounds its own chord: the grid, stacked.
    fn stacking(&self) -> bool {
        self.mode == Mode::Grid && self.keys == Keys::Stack
    }

    fn spread_now(&self) -> Spread {
        self.overlay.spread.unwrap_or(self.spread)
    }

    fn bass_now(&self) -> Bass {
        self.overlay.bass.unwrap_or(self.bass)
    }

    /// The range, moved by the voicing keys' octaves and kept on the keys —
    /// on the grid, the octave of the key whose chord is sounding. Octaves
    /// up stop where the top would pass C8 (see [`CEILING`]).
    fn range(&self) -> (u8, u8) {
        if let Some(key) = self.fingers.key.filter(|_| self.mode == Mode::Grid) {
            return grid::band(key);
        }
        let room = (i16::from(CEILING) - i16::from(self.low.max(self.high))).max(0);
        let shift = (i16::from(self.overlay.octaves) * 12).min(room - room % 12);
        let at = |n: u8| (i16::from(n) + shift).clamp(0, 127) as u8;
        (at(self.low), at(self.high))
    }

    /// The pitch class the bottom-left pad plays.
    fn corner(&self) -> u8 {
        (self.start.root + self.scroll) % 12
    }

    /// Back to the start chord, silently: the trail cleared, the voicing
    /// sat in the middle of the range, the voicing keys' changes and the
    /// pads' scroll put back.
    fn go_home(&mut self) {
        self.walk = Walk::at(self.start);
        self.colour = Colour::Plain;
        self.overlay = Overlay::default();
        self.scroll = 0;
        self.fingers.key = None;
        self.voicing = Voicing::default();
        self.bass_note = None;
        self.revoice_silently();
        self.moved = 0;
        self.zone_at = None;
        self.last_move = None;
        self.hold_nothing_back();
    }

    /// Back to the start chord at `offset` — a play beginning, a loop going
    /// round, a clip starting. A chord still ringing there, held or latched,
    /// rings on as the start chord rather than falling silent; held pads
    /// ring on as themselves, voiced afresh.
    fn restart(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        if self.mode == Mode::Grid {
            return self.restart_grid(offset, out);
        }
        let ringing = self.sounding != 0;
        self.go_home();
        // Home puts back the voicing keys' latch too: a chord only they
        // kept, with no key down, is let go here rather than left hanging.
        self.release_if_lifted(offset, out);
        if ringing && self.sounding != 0 {
            self.sound(offset, false, out);
        }
    }

    /// The chord the zone's keys name, reduced to one of the 24: a minor
    /// third and no major makes it minor, anything else major.
    fn zone_chord(&self) -> Triad {
        let bass = self.zone.trailing_zeros() as u8;
        let heard = Heard::recognise(self.zone_pcs(), bass);
        let minor = heard.quality.is_some_and(|q| {
            let iv = QUALITIES[q].intervals;
            iv.contains(&3) && !iv.contains(&4)
        });
        Triad::new(heard.root, minor)
    }

    /// The pitch classes of the zone's keys down. A walk over them only —
    /// ten fingers at most.
    fn zone_pcs(&self) -> u16 {
        let mut held = 0u16;
        let mut keys = self.zone;
        while keys != 0 {
            held |= 1 << (keys.trailing_zeros() % 12);
            keys &= keys - 1;
        }
        held
    }

    /// Whether `key` is one of the start zone's.
    fn in_zone(&self, key: u8) -> bool {
        match self.mode {
            Mode::Simple => key < self.split,
            Mode::Layers => Layer::of_key(key) == Layer::Start,
            Mode::Pads | Mode::Grid => false,
        }
    }

    /// What the panel is told besides the walk.
    fn played(&self) -> Played {
        Played {
            colour: self.colour,
            flip: self.overlay.flip,
            layer: self.layer,
            corner: self.corner(),
            // The grid has no voicing keys: there the field tells the
            // panel which row was played last, so a window of the rows
            // stays on it after the keys come up.
            octaves: match self.fingers.key.filter(|_| self.mode == Mode::Grid) {
                Some(key) => (grid::octave(key) - grid::HOME_OCTAVE).clamp(-3, 3) as i8,
                None => self.overlay.octaves,
            },
        }
    }
}

/// The newest of `keys` by `at`, when each went down: a mono synth's
/// last-note rule. A walk over the keys held — a hand's worth.
fn newest(mut keys: u128, at: impl Fn(u8) -> u32) -> Option<u8> {
    let mut newest: Option<u8> = None;
    while keys != 0 {
        let key = keys.trailing_zeros() as u8;
        keys &= keys - 1;
        if newest.is_none_or(|n| at(key) > at(n)) {
            newest = Some(key);
        }
    }
    newest
}

impl MidiEffect for Tonnetz {
    fn name(&self) -> &'static str {
        "tonnetz"
    }

    fn init(&mut self, sample_rate: f64, _max_block: usize) {
        self.catch = catch_samples(sample_rate);
    }

    fn process(&mut self, input: &[MidiEvent], out: &mut Vec<MidiEvent>, ctx: &MidiFxContext) {
        // A mode change lets go of everything first, its offs out through
        // the chain, so nothing a key started under the old mode hangs.
        if self.switched {
            self.switched = false;
            self.let_go(0, out);
            self.go_home();
        }
        // The panel's cue next.
        match self.cue.take() {
            Some(MidiFxCue::Silence) => self.silence(0, out),
            Some(MidiFxCue::Home) => {
                self.silence(0, out);
                self.go_home();
            }
            None => {}
        }
        // The walk starts again from the start chord where a play begins,
        // where the playhead goes back — a loop's wrap, which always begins
        // a block — and where a clip begins: at the block's start for the
        // first two, at the clip's first sample for the last.
        // Both can fall in one block — a clip beginning later in the block a
        // loop went round in — and each starts the walk again, in order.
        let begun = ctx.playing && (!self.playing || ctx.first_tick < self.last_tick);
        let mut restarts = [begun.then_some(0u32), ctx.clip_start.filter(|&at| !begun || at > 0)];
        self.playing = ctx.playing;
        self.last_tick = ctx.first_tick;
        if self.release {
            self.release = false;
            self.release_if_lifted(0, out);
        }
        if self.revoice {
            self.revoice = false;
            if self.stacking() {
                self.restack();
            } else {
                self.revoice_silently();
            }
            if self.sounding != 0 {
                self.sound(0, false, out);
            }
        }
        // Zone ons taken ahead of their turn, so they are not taken twice.
        let mut early = [0u64; SEEN_WORDS];
        let taken = |early: &[u64; SEEN_WORDS], i: usize| i < SEEN_WORDS * 64 && early[i / 64] & 1 << (i % 64) != 0;
        for (i, ev) in input.iter().enumerate() {
            if taken(&early, i) {
                continue;
            }
            // A restart lands at its moment: after the offs that close the
            // clip before, there, and before anything later — so where the
            // block edges fall never moves it past a key.
            for pending in &mut restarts {
                let due = |at: u32| ev.sample_offset > at || (is_on(ev) && ev.sample_offset >= at);
                if let Some(at) = pending.filter(|&at| due(at)) {
                    *pending = None;
                    self.third_due(self.clock + u64::from(at), out);
                    self.restart(at, out);
                }
            }
            // A third held back whose catch ran out before this key sounds
            // first, at its own sample.
            self.third_due(self.clock + u64::from(ev.sample_offset), out);
            if is_on(ev) && self.in_zone(ev.data1 & 0x7F) {
                // The zone's keys struck at the same sample — a chord in a
                // clip — arrive one by one: they name the chord together.
                // Keys a few milliseconds apart are taken each at its own
                // moment, the late one amending the chord (see
                // `press_zone`), so the block edges never decide what is
                // heard. The look ahead stops at any off, so a key let go
                // is never taken before its release — n² steps at most over
                // the layer's bounded buffer, a handful in any block.
                let mut keys = 1u128 << (ev.data1 & 0x7F);
                for (j, ahead) in input.iter().enumerate().skip(i + 1) {
                    if ahead.sample_offset != ev.sample_offset || is_off(ahead) {
                        break;
                    }
                    if j < SEEN_WORDS * 64 && is_on(ahead) && self.in_zone(ahead.data1 & 0x7F) {
                        early[j / 64] |= 1 << (j % 64);
                        keys |= 1 << (ahead.data1 & 0x7F);
                    }
                }
                self.note_seen(ev.data1 & 0x7F);
                self.press_zone(*ev, keys, out);
            } else if is_on(ev) {
                self.press(*ev, out);
            } else if is_off(ev) {
                self.lift(*ev, out);
            } else {
                self.other(*ev, out);
            }
        }
        for at in restarts.into_iter().flatten() {
            self.third_due(self.clock + u64::from(at), out);
            self.restart(at, out);
        }
        self.third_due(self.clock + u64::from(ctx.num_frames), out);
        self.clock += u64::from(ctx.num_frames);
    }

    fn flush(&mut self, out: &mut Vec<MidiEvent>) {
        // The chord closes now and the keys are forgotten; the walk stays
        // where it is.
        self.let_go(0, out);
    }

    fn reset(&mut self) {
        self.sounding = 0;
        self.chord_live = false;
        self.set = 0;
        self.held = 0;
        self.zone = 0;
        self.bass_keys = 0;
        self.swallow = 0;
        self.fingers.book.clear();
        self.revoice = false;
        self.release = false;
        self.switched = false;
        self.cue = None;
        self.playing = false;
        self.last_tick = 0;
        self.clock = 0;
        self.go_home();
    }

    fn cue(&mut self, cue: MidiFxCue) {
        self.cue = Some(cue);
    }

    fn parameter_count(&self) -> usize {
        TONNETZ_PARAMS.len()
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        TONNETZ_PARAMS.get(index).copied()
    }

    fn get_parameter(&self, index: usize) -> f32 {
        let flag = |b: bool| f32::from(u8::from(b));
        match index {
            TONNETZ_MODE_PARAM => self.mode as u8 as f32,
            TONNETZ_SPLIT_PARAM => f32::from(self.split),
            TONNETZ_START_PARAM => f32::from(self.start.index()),
            TONNETZ_LOW_PARAM => f32::from(self.low),
            TONNETZ_HIGH_PARAM => f32::from(self.high),
            TONNETZ_VOICING_PARAM => flag(self.spread == Spread::Open),
            TONNETZ_BASS_PARAM => self.bass as u8 as f32,
            TONNETZ_CHORD_PARAM => f32::from(self.knob_colour.knob()),
            TONNETZ_LATCH_PARAM => flag(self.latch),
            TONNETZ_TRAIL_PARAM => f32::from(self.trail),
            TONNETZ_PADS_PARAM => f32::from(self.grid.index()),
            TONNETZ_FIRST_PARAM => f32::from(self.first),
            TONNETZ_KEYS_PARAM => self.keys as u8 as f32,
            TONNETZ_REPEAT_PARAM => flag(self.repeat == Repeat::Stay),
            _ => 0.0,
        }
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let before = self.get_parameter(index);
        let note = |lo: i32, hi: i32| (value.round() as i32).clamp(lo, hi) as u8;
        match index {
            TONNETZ_MODE_PARAM => self.mode = Mode::from_index(note(0, 3)),
            TONNETZ_SPLIT_PARAM => self.split = note(24, 96),
            TONNETZ_START_PARAM => {
                self.start = Triad::from_index(note(0, 23));
                // A walk that has not left home yet moves with it, so the
                // first key played walks from the chord the knob shows.
                if self.walk.trail().is_empty() && self.sounding == 0 {
                    self.go_home();
                }
            }
            TONNETZ_LOW_PARAM => self.low = note(24, 96),
            TONNETZ_HIGH_PARAM => self.high = note(36, 108),
            TONNETZ_VOICING_PARAM => self.spread = if value >= 0.5 { Spread::Open } else { Spread::Close },
            TONNETZ_BASS_PARAM => self.bass = Bass::from_index(note(0, 2)),
            // The old 7ths knob saved 0 and 1: the triad and the 7th.
            TONNETZ_CHORD_PARAM => self.knob_colour = Colour::from_knob(note(0, Colour::KNOB.len() as i32 - 1)),
            TONNETZ_LATCH_PARAM => {
                self.latch = value >= 0.5;
                // Latch off with the hands up: the chord it was keeping goes
                // now, as it would have at the release.
                self.release = !self.latch;
            }
            TONNETZ_TRAIL_PARAM => self.trail = note(0, walk::MAX_TRAIL as i32),
            TONNETZ_PADS_PARAM => self.grid = Grid::from_index(note(0, 3)),
            TONNETZ_FIRST_PARAM => self.first = note(0, 127),
            TONNETZ_KEYS_PARAM => self.keys = if value >= 0.5 { Keys::Stack } else { Keys::One },
            TONNETZ_REPEAT_PARAM => self.repeat = if value >= 0.5 { Repeat::Stay } else { Repeat::Walk },
            _ => {}
        }
        let changed = (self.get_parameter(index) - before).abs() > f32::EPSILON;
        // The grid's keys turned under held keys reads them another way:
        // let go of everything, as a mode change does.
        let regrip = index == TONNETZ_KEYS_PARAM && self.mode == Mode::Grid;
        if (index == TONNETZ_MODE_PARAM || regrip) && changed {
            self.switched = true;
        }
        let shapes = matches!(
            index,
            TONNETZ_LOW_PARAM | TONNETZ_HIGH_PARAM | TONNETZ_VOICING_PARAM | TONNETZ_BASS_PARAM | TONNETZ_CHORD_PARAM
        );
        // A new start chord is a new key: chords "in key" change colour.
        let rekey = index == TONNETZ_START_PARAM && self.colour_now() == Colour::InKey;
        if (shapes || rekey) && changed {
            self.revoice = true;
        }
    }

    fn hand_keys(&self) -> HandKeys {
        HandKeys { chord: self.voiced(), pressed: self.held, fitted: self.moved, again: self.again_keys() }
    }

    fn walk_word(&self) -> u64 {
        self.walk.to_bits(self.chord_live && self.sounding != 0) | self.played().bits()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_chords;
#[cfg(test)]
mod tests_grid;
#[cfg(test)]
mod tests_layers;
#[cfg(test)]
mod tests_repeat;
