//! The Tonnetz: a chord that walks the tone network, one key a move.
//!
//! The device holds a chord — a triangle of the lattice (see [`lattice`])
//! — and keys move it. Three ways to play, by the mode knob:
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
//!
//! Each new chord is voice-led from the last (see [`voice`]): the voicing
//! that moves the hand least, inside the range, so a move along the
//! lattice sounds as one or two voices sliding while the rest hold.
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
//! chord. While the transport is stopped, the walk goes wherever the hands
//! take it.
//!
//! Everything runs on the audio thread: fixed arrays, bitsets of the 128
//! keys, and a few dozen candidate voicings on a chord change.

use phosphor_plugin::MidiEvent;

use super::book::{is_off, is_on, push};
use super::{catch_samples, HandKeys, Heard, MidiEffect, MidiFxContext, MidiFxCue, SEEN_WORDS};
use crate::chord_vocab::QUALITIES;
use crate::fx::FxParamInfo;

mod hands;
pub mod lattice;
pub mod layers;
pub mod pads;
mod played;
pub mod voice;
pub mod walk;

pub use hands::{layer_zone_keys, zone_keys};
pub use played::Played;

use lattice::Triad;
use layers::{Colour, Layer};
use pads::Grid;
use voice::{lead, Spread, Voicing};
use walk::Walk;

/// Panel words for the mode knob. A device saved before the layers came
/// holds 0 and plays as it always did.
pub const TONNETZ_MODE_LABELS: [&str; 3] = ["simple", "layers", "pads"];

/// Panel words for the bass knob.
pub const BASS_LABELS: [&str; 3] = ["off", "root", "lowest"];

/// The 24 chords the start knob steps through, each spelled the way its
/// key signature writes it.
pub const TRIAD_LABELS: [&str; 24] = [
    "C", "Cm", "Db", "C#m", "D", "Dm", "Eb", "Ebm", "E", "Em", "F", "Fm", "F#", "F#m", "G", "Gm", "Ab", "G#m",
    "A", "Am", "Bb", "Bbm", "B", "Bm",
];

pub const TONNETZ_MODE_PARAM: usize = 0;
pub const TONNETZ_SPLIT_PARAM: usize = 1;
pub const TONNETZ_START_PARAM: usize = 2;
pub const TONNETZ_LOW_PARAM: usize = 3;
pub const TONNETZ_HIGH_PARAM: usize = 4;
pub const TONNETZ_VOICING_PARAM: usize = 5;
pub const TONNETZ_BASS_PARAM: usize = 6;
pub const TONNETZ_SEVENTHS_PARAM: usize = 7;
pub const TONNETZ_LATCH_PARAM: usize = 8;
pub const TONNETZ_TRAIL_PARAM: usize = 9;
pub const TONNETZ_PADS_PARAM: usize = 10;
pub const TONNETZ_FIRST_PARAM: usize = 11;

/// The Tonnetz's parameter table, exported for the panel. New knobs go on
/// the end, so a session saved with fewer opens with the rest at their
/// defaults.
pub const TONNETZ_PARAMS: [FxParamInfo; 12] = [
    // New devices play the layers; 0 is the simple layout older sessions
    // saved.
    FxParamInfo { name: "mode", unit: "", min: 0.0, max: 2.0, default: 1.0 },
    // The chordulator's split, range and default alike.
    FxParamInfo { name: "split", unit: "", min: 24.0, max: 96.0, default: 60.0 },
    // A triad index: root × 2, plus one for minor.
    FxParamInfo { name: "start", unit: "", min: 0.0, max: 23.0, default: 0.0 },
    // F3 to F5: low triads below F3 turn to mud, and two octaves leave the
    // voices room to move.
    FxParamInfo { name: "low", unit: "", min: 24.0, max: 96.0, default: 53.0 },
    FxParamInfo { name: "high", unit: "", min: 36.0, max: 108.0, default: 77.0 },
    // The chord device's words: 0 = close, 1 = drop2.
    FxParamInfo { name: "voicing", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "bass", unit: "", min: 0.0, max: 2.0, default: 0.0 },
    FxParamInfo { name: "7ths", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "latch", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    FxParamInfo { name: "trail", unit: "", min: 0.0, max: walk::MAX_TRAIL as f32, default: 4.0 },
    // The pad layout, the Launchpad's by default.
    FxParamInfo { name: "pads", unit: "", min: 0.0, max: 3.0, default: 3.0 },
    // The bottom-left pad's note: C2, where pad controllers start.
    FxParamInfo { name: "first", unit: "", min: 0.0, max: 127.0, default: 36.0 },
];

/// The narrowest range every voicing fits in: a drop2 seventh spans
/// nineteen semitones.
pub const MIN_RANGE: u8 = 19;

/// How far the voicing keys can move the range: three octaves each way.
const MAX_OCTAVES: i8 = 3;

/// The keys under C2, where the bass layer lives.
const BASS_KEYS: usize = 36;

/// How the keys are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Simple,
    Layers,
    Pads,
}

impl Mode {
    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Simple,
            1 => Self::Layers,
            _ => Self::Pads,
        }
    }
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
    sevenths: Option<bool>,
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
    sevenths: bool,
    latch: bool,
    /// How much of the trail the panel draws. Kept here only so the knob
    /// reads back like every other; the walk always remembers its eight.
    trail: u8,
    /// The pad layout: which note is which pad.
    grid: Grid,
    first: u8,
    walk: Walk,
    /// The colour the chord in force sounds with.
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
    /// When the zone last named a chord, and the voicing and bass from
    /// before it: a key landing with that one amends the chord instead of
    /// stepping again, voiced from where the hand was.
    zone_at: Option<u64>,
    before: (Voicing, Option<u8>),
    /// Whether the zone's last chord was a step on the trail, rather than
    /// the chord already in force named again — only a step is amended.
    zone_stepped: bool,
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
            sevenths: false,
            latch: false,
            trail: 4,
            grid: Grid::Launchpad,
            first: 36,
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
            before: (Voicing::default(), None),
            zone_stepped: false,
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

    fn latched(&self) -> bool {
        self.overlay.latch.unwrap_or(self.latch)
    }

    fn sevenths_now(&self) -> bool {
        self.overlay.sevenths.unwrap_or(self.sevenths)
    }

    fn spread_now(&self) -> Spread {
        self.overlay.spread.unwrap_or(self.spread)
    }

    fn bass_now(&self) -> Bass {
        self.overlay.bass.unwrap_or(self.bass)
    }

    /// The range, moved by the voicing keys' octaves and kept on the keys.
    fn range(&self) -> (u8, u8) {
        let shift = i16::from(self.overlay.octaves) * 12;
        let at = |n: u8| (i16::from(n) + shift).clamp(0, 127) as u8;
        (at(self.low), at(self.high))
    }

    /// The pitch class the bottom-left pad plays.
    fn corner(&self) -> u8 {
        (self.start.root + self.scroll) % 12
    }

    /// The chord's colour: the one it landed with, or the 7ths knob's.
    fn colour_now(&self) -> Colour {
        if self.colour == Colour::Plain && self.sevenths_now() { Colour::Seventh } else { self.colour }
    }

    /// The chord's tones: the walk's chord in its colour or, on the pads,
    /// the classes the pads hold — the triad in its colour when they are
    /// exactly one, otherwise each held class, the four lowest at most.
    fn tones(&self) -> ([u8; voice::MAX_TONES], usize) {
        if self.mode != Mode::Pads || self.set == 0 || self.set == self.walk.chord.mask() {
            return self.colour_now().tones(self.walk.chord);
        }
        let mut tones = [0; voice::MAX_TONES];
        let mut n = 0;
        for pc in (0..12u8).filter(|pc| self.set & 1 << pc != 0).take(voice::MAX_TONES) {
            tones[n] = pc;
            n += 1;
        }
        (tones, n)
    }

    /// The chord's root, for the bass: the walk's chord while it sounds
    /// whole; on the pads otherwise, the lowest pad down.
    fn root(&self) -> u8 {
        let pads = self.held & !self.bass_keys;
        if self.mode == Mode::Pads && self.set != 0 && self.walk.chord.mask() & !self.set != 0 && pads != 0 {
            return self.pad_pc[pads.trailing_zeros() as usize];
        }
        self.walk.chord.root
    }

    /// Back to the start chord, silently: the trail cleared, the voicing
    /// sat in the middle of the range, the voicing keys' changes and the
    /// pads' scroll put back.
    fn go_home(&mut self) {
        self.walk = Walk::at(self.start);
        self.colour = Colour::Plain;
        self.overlay = Overlay::default();
        self.scroll = 0;
        self.voicing = Voicing::default();
        self.bass_note = None;
        self.revoice_silently();
        self.moved = 0;
        self.zone_at = None;
    }

    /// The voicing worked out again for the chord in force, from the one
    /// before, and the bass under it.
    fn revoice_silently(&mut self) {
        let (tones, n) = self.tones();
        let (low, high) = self.range();
        let next = lead(&self.voicing, &tones[..n], self.spread_now(), low, high);
        self.settle(next);
    }

    /// `next` is the voicing now: the bass worked out under it, and what
    /// moved noted for the panel.
    fn settle(&mut self, next: Voicing) {
        self.bass_note = self.bass_for(&next);
        self.moved = next.keys() & !self.voicing.keys();
        self.voicing = next;
    }

    /// The bass note under `voicing`: a bass key's while one is down,
    /// otherwise the knob's (or the voicing keys').
    fn bass_for(&self, voicing: &Voicing) -> Option<u8> {
        if let Some(key) = self.bass_key() {
            return self.bass_under(key % 12);
        }
        match self.bass_now() {
            Bass::Off => None,
            Bass::Lowest => voicing.lowest().and_then(|n| n.checked_sub(12)),
            Bass::Root => self.bass_under(self.root()),
        }
    }

    /// The bass key heard: the newest of those down. A walk over the bass
    /// keys held — a hand's worth at most.
    fn bass_key(&self) -> Option<u8> {
        let mut keys = self.bass_keys;
        let mut newest: Option<u8> = None;
        while keys != 0 {
            let key = keys.trailing_zeros() as u8;
            keys &= keys - 1;
            let at = |k: u8| self.bass_at[usize::from(k)];
            if newest.is_none_or(|n| at(key) > at(n)) {
                newest = Some(key);
            }
        }
        newest
    }

    /// Pitch class `pc` under the range: of its pitches from a fifth under
    /// the octave below the range up to the range, the one nearest the
    /// last bass, or the octave just under the range when there is none.
    fn bass_under(&self, pc: u8) -> Option<u8> {
        let low = i32::from(self.range().0);
        let aim = self.bass_note.map_or(low - 6, i32::from);
        (low - 17..low)
            .filter(|p| *p >= 0 && p.rem_euclid(12) == i32::from(pc))
            .min_by_key(|p| ((p - aim).abs(), *p))
            .map(|p| p as u8)
    }

    /// The chord as voiced, sounding or resting: its voicing and its bass.
    fn voiced(&self) -> u128 {
        self.voicing.keys() | self.bass_note.map_or(0, |b| 1u128 << b)
    }

    /// The notes the device sounds: the chord while it is live, or a bass
    /// key's note alone while one is down.
    fn target(&self) -> u128 {
        if self.chord_live {
            self.voiced()
        } else if self.bass_keys != 0 {
            self.bass_note.map_or(0, |b| 1u128 << b)
        } else {
            0
        }
    }

    /// Back to the start chord at `offset` — a play beginning, a loop going
    /// round, a clip starting. A chord still ringing there, held or latched,
    /// rings on as the start chord rather than falling silent; held pads
    /// ring on as themselves, voiced afresh.
    fn restart(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        let ringing = self.sounding != 0;
        self.go_home();
        // Home puts back the voicing keys' latch too: a chord only they
        // kept, with no key down, is let go here rather than left hanging.
        self.release_if_lifted(offset, out);
        if ringing && self.sounding != 0 {
            self.sound(offset, false, out);
        }
    }

    /// Make the instrument hear [`Self::target`]: offs for what leaves,
    /// then ons for what arrives.
    fn sound(&mut self, offset: u32, again: bool, out: &mut Vec<MidiEvent>) {
        let target = self.target();
        let (offs, ons) = if again { (self.sounding, target) } else { (self.sounding & !target, target & !self.sounding) };
        emit(offs, MidiEvent { sample_offset: offset, status: 0x80, data1: 0, data2: 0 }, out);
        emit(ons, MidiEvent { sample_offset: offset, status: 0x90, data1: 0, data2: self.velocity.max(1) }, out);
        self.sounding = target;
    }

    /// Offs for everything sounding; the chord and the pads let go.
    fn silence(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        emit(self.sounding, MidiEvent { sample_offset: offset, status: 0x80, data1: 0, data2: 0 }, out);
        self.sounding = 0;
        self.chord_live = false;
        self.set = 0;
    }

    /// Everything stopped and every key forgotten: the offs the keys send
    /// later pass through, closing nothing.
    fn let_go(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        self.silence(offset, out);
        self.held = 0;
        self.zone = 0;
        self.bass_keys = 0;
        self.swallow = 0;
    }

    /// The chord the zone's keys name, reduced to one of the 24: a minor
    /// third and no major makes it minor, anything else major.
    fn zone_chord(&self) -> Triad {
        let bass = self.zone.trailing_zeros() as u8;
        let mut held = 0u16;
        // A walk over the zone's keys only — ten fingers at most.
        let mut keys = self.zone;
        while keys != 0 {
            held |= 1 << (keys.trailing_zeros() % 12);
            keys &= keys - 1;
        }
        let heard = Heard::recognise(held, bass);
        let minor = heard.quality.is_some_and(|q| {
            let iv = QUALITIES[q].intervals;
            iv.contains(&3) && !iv.contains(&4)
        });
        Triad::new(heard.root, minor)
    }

    /// Whether `key` is one of the start zone's.
    fn in_zone(&self, key: u8) -> bool {
        match self.mode {
            Mode::Simple => key < self.split,
            Mode::Layers => Layer::of_key(key) == Layer::Start,
            Mode::Pads => false,
        }
    }

    /// What the panel is told besides the walk.
    fn played(&self) -> Played {
        Played {
            colour: self.colour_now(),
            layer: self.layer,
            corner: self.corner(),
            octaves: self.overlay.octaves,
        }
    }
}


/// One event per key of `set`, lowest first, each `template` on that key.
fn emit(mut set: u128, template: MidiEvent, out: &mut Vec<MidiEvent>) {
    while set != 0 {
        let note = set.trailing_zeros() as u8;
        set &= set - 1;
        push(out, MidiEvent { data1: note, ..template });
    }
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
            self.revoice_silently();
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
            // A restart lands before the first key struck at or after it,
            // after the offs that close the clip before.
            for pending in &mut restarts {
                if let Some(at) = pending.filter(|&at| is_on(ev) && ev.sample_offset >= at) {
                    *pending = None;
                    self.restart(at, out);
                }
            }
            if is_on(ev) && self.in_zone(ev.data1 & 0x7F) {
                // The zone's keys struck together arrive one by one: those
                // landing within the catch of this one, in this block, name
                // the chord with it. The look ahead stops at any off, so a
                // key let go is never taken before its release, and runs
                // only on a zone key and only to the horizon — n² steps at
                // most over the layer's bounded buffer, a handful in any
                // block a hand can make.
                let horizon = u64::from(ev.sample_offset) + self.catch;
                let mut keys = 1u128 << (ev.data1 & 0x7F);
                for (j, ahead) in input.iter().enumerate().skip(i + 1) {
                    if u64::from(ahead.sample_offset) > horizon || is_off(ahead) {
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
            self.restart(at, out);
        }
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
            TONNETZ_SEVENTHS_PARAM => flag(self.sevenths),
            TONNETZ_LATCH_PARAM => flag(self.latch),
            TONNETZ_TRAIL_PARAM => f32::from(self.trail),
            TONNETZ_PADS_PARAM => f32::from(self.grid.index()),
            TONNETZ_FIRST_PARAM => f32::from(self.first),
            _ => 0.0,
        }
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let before = self.get_parameter(index);
        let note = |lo: i32, hi: i32| (value.round() as i32).clamp(lo, hi) as u8;
        match index {
            TONNETZ_MODE_PARAM => self.mode = Mode::from_index(note(0, 2)),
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
            TONNETZ_SEVENTHS_PARAM => self.sevenths = value >= 0.5,
            TONNETZ_LATCH_PARAM => {
                self.latch = value >= 0.5;
                // Latch off with the hands up: the chord it was keeping goes
                // now, as it would have at the release.
                self.release = !self.latch;
            }
            TONNETZ_TRAIL_PARAM => self.trail = note(0, walk::MAX_TRAIL as i32),
            TONNETZ_PADS_PARAM => self.grid = Grid::from_index(note(0, 3)),
            TONNETZ_FIRST_PARAM => self.first = note(0, 127),
            _ => {}
        }
        let changed = (self.get_parameter(index) - before).abs() > f32::EPSILON;
        if index == TONNETZ_MODE_PARAM && changed {
            self.switched = true;
        }
        let shapes = matches!(
            index,
            TONNETZ_LOW_PARAM | TONNETZ_HIGH_PARAM | TONNETZ_VOICING_PARAM | TONNETZ_BASS_PARAM | TONNETZ_SEVENTHS_PARAM
        );
        if shapes && changed {
            self.revoice = true;
        }
    }

    fn hand_keys(&self) -> HandKeys {
        HandKeys { chord: self.voiced(), pressed: self.held, fitted: self.moved }
    }

    fn walk_word(&self) -> u64 {
        self.walk.to_bits(self.chord_live && self.sounding != 0) | self.played().bits()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_layers;
