//! The Tonnetz: a chord that walks the tone network, one key a move.
//!
//! The device holds a chord — a triangle of the lattice (see [`lattice`])
//! — and every key plays a move from it (see [`walk`]): above the split,
//! each pitch class of the octave is one move, the same in every octave;
//! below it, the lowest key names a chord to jump to, the chordulator's
//! way (one key its major triad, a minor third with it the minor). Each new
//! chord is voice-led from the last (see [`voice`]): the voicing that moves
//! the hand least, inside the range, so a move along the lattice sounds as
//! one or two voices sliding while the rest hold.
//!
//! The chord sounds while any key the device took is down. Notes the two
//! chords share are tied — only the voices that change strike again, at
//! the new key's velocity — and the stay key (C) strikes the whole chord
//! afresh. Letting go of the last key releases it; latch keeps it ringing
//! until the next key moves it, or until it is stopped. Everything else —
//! the sustain pedal, the wheels, aftertouch — passes through.
//!
//! Every play, every lap of a loop and every clip starts again from the
//! start chord, so a clip of moves plays the same chords wherever it is
//! heard from, a print is what playback plays, and an export is what
//! playback was. A chord ringing at that moment, held or latched, rings on
//! as the start chord. While the transport is stopped, the walk goes
//! wherever the hands take it.
//!
//! Everything runs on the audio thread: fixed arrays, bitsets of the 128
//! keys, and a few dozen candidate voicings on a chord change.

use phosphor_plugin::MidiEvent;

use super::book::{is_off, is_on, push};
use super::{catch_samples, HandKeys, Heard, MidiEffect, MidiFxContext, MidiFxCue, SEEN_WORDS};
use crate::chord_vocab::QUALITIES;
use crate::fx::FxParamInfo;

pub mod lattice;
pub mod voice;
pub mod walk;

use lattice::Triad;
use voice::{lead, Spread, Voicing};
use walk::{Move, Walk};

/// Panel words for the mode knob. The lattice and map modes come later.
pub const TONNETZ_MODE_LABELS: [&str; 1] = ["walk"];

/// Panel words for the bass knob.
pub const BASS_LABELS: [&str; 3] = ["off", "root", "lowest"];

/// The 24 chords the start knob steps through, each spelled the way its
/// key signature writes it.
pub const TRIAD_LABELS: [&str; 24] = [
    "C", "Cm", "Db", "C#m", "D", "Dm", "Eb", "Ebm", "E", "Em", "F", "Fm", "F#", "F#m", "G", "Gm", "Ab", "G#m",
    "A", "Am", "Bb", "Bbm", "B", "Bm",
];

pub const TONNETZ_SPLIT_PARAM: usize = 1;
pub const TONNETZ_START_PARAM: usize = 2;
pub const TONNETZ_LOW_PARAM: usize = 3;
pub const TONNETZ_HIGH_PARAM: usize = 4;
pub const TONNETZ_VOICING_PARAM: usize = 5;
pub const TONNETZ_BASS_PARAM: usize = 6;
pub const TONNETZ_SEVENTHS_PARAM: usize = 7;
pub const TONNETZ_LATCH_PARAM: usize = 8;
pub const TONNETZ_TRAIL_PARAM: usize = 9;

/// The Tonnetz's parameter table, exported for the panel.
pub const TONNETZ_PARAMS: [FxParamInfo; 10] = [
    // Only the walk so far; the knob is there so the mode is never hidden.
    FxParamInfo { name: "mode", unit: "", min: 0.0, max: 0.0, default: 0.0 },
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
];

/// The narrowest range every voicing fits in: a drop2 seventh spans
/// nineteen semitones.
pub const MIN_RANGE: u8 = 19;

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

/// The device.
pub struct Tonnetz {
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
    walk: Walk,
    /// The chord's voicing, kept while silent so the next chord is led
    /// from it.
    voicing: Voicing,
    bass_note: Option<u8>,
    /// The pitches the instrument has been given ons for.
    sounding: u128,
    /// The notes the last change struck that the chord before did not
    /// hold — what the panel lights as moved.
    moved: u128,
    /// The keys down that the device took, both sides of the split, and
    /// the zone's among them.
    held: u128,
    zone: u128,
    /// The last velocity struck, for a re-voice under a held chord.
    velocity: u8,
    /// A knob that shapes the voicing moved: the next block re-voices what
    /// is sounding, ties kept.
    revoice: bool,
    /// Latch came off with no key down: the next block releases.
    release: bool,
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
            split: 60,
            start: Triad::C,
            low: 53,
            high: 77,
            spread: Spread::Close,
            bass: Bass::Off,
            sevenths: false,
            latch: false,
            trail: 4,
            walk: Walk::at(Triad::C),
            voicing: Voicing::default(),
            bass_note: None,
            sounding: 0,
            moved: 0,
            held: 0,
            zone: 0,
            velocity: 100,
            revoice: false,
            release: false,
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

    /// The chord's tones, root first: the triad, and its seventh when the
    /// knob asks.
    fn tones(&self) -> ([u8; voice::MAX_TONES], usize) {
        let [r, t, f] = self.walk.chord.tones();
        if self.sevenths {
            ([r, t, f, self.walk.chord.seventh()], 4)
        } else {
            ([r, t, f, 0], 3)
        }
    }

    /// Back to the start chord, silently, the trail cleared and the voicing
    /// sat in the middle of the range.
    fn go_home(&mut self) {
        self.walk = Walk::at(self.start);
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
        let next = lead(&self.voicing, &tones[..n], self.spread, self.low, self.high);
        self.bass_note = self.bass_for(&next);
        self.moved = next.keys() & !self.voicing.keys();
        self.voicing = next;
    }

    /// The bass note under `voicing`, by the knob.
    fn bass_for(&self, voicing: &Voicing) -> Option<u8> {
        match self.bass {
            Bass::Off => None,
            Bass::Lowest => voicing.lowest().and_then(|n| n.checked_sub(12)),
            Bass::Root => {
                // The root's pitches from a fifth under the octave below
                // the range up to the range: the one nearest the last bass,
                // or the octave just under the range when there is none.
                let root = i32::from(self.walk.chord.root);
                let low = i32::from(self.low);
                let aim = self.bass_note.map_or(low - 6, i32::from);
                (low - 17..low)
                    .filter(|p| *p >= 0 && p.rem_euclid(12) == root)
                    .min_by_key(|p| ((p - aim).abs(), *p))
                    .map(|p| p as u8)
            }
        }
    }

    /// The notes the chord sounds: its voicing and its bass.
    fn target(&self) -> u128 {
        self.voicing.keys() | self.bass_note.map_or(0, |b| 1u128 << b)
    }

    /// Move to `to` and sound it at `offset`: voice-led, shared notes tied,
    /// or everything struck again when `again`. Answers whether the walk
    /// took a step.
    fn step(&mut self, to: Triad, velocity: u8, offset: u32, again: bool, out: &mut Vec<MidiEvent>) -> bool {
        let stepped = self.walk.go(to);
        self.revoice_silently();
        self.velocity = velocity;
        self.sound(offset, again, out);
        stepped
    }

    /// Back to the start chord at `offset` — a play beginning, a loop going
    /// round, a clip starting. A chord still ringing there, held or latched,
    /// rings on as the start chord rather than falling silent.
    fn restart(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        let ringing = self.sounding != 0;
        self.go_home();
        if ringing {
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

    /// Offs for everything sounding.
    fn silence(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        emit(self.sounding, MidiEvent { sample_offset: offset, status: 0x80, data1: 0, data2: 0 }, out);
        self.sounding = 0;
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

    /// A move key's on: one step.
    fn press_move(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        self.held |= 1 << key;
        self.zone_at = None;
        let mv = Move::of_key(key);
        let to = mv.apply(self.walk.chord);
        self.step(to, ev.data2, ev.sample_offset, mv == Move::Stay, out);
    }

    /// Zone keys struck together — `keys`, landing at `ev`'s moment — name
    /// one chord. A key landing within the catch of the zone's last chord
    /// amends that chord rather than stepping again, so a triad struck
    /// across two blocks is one step on the trail, voiced from where the
    /// hand was before it.
    fn press_zone(&mut self, ev: MidiEvent, keys: u128, out: &mut Vec<MidiEvent>) {
        let now = self.clock + u64::from(ev.sample_offset);
        let amend = self.zone_at.is_some_and(|at| now.saturating_sub(at) <= self.catch) && self.zone != 0;
        self.held |= keys;
        self.zone |= keys;
        let to = self.zone_chord();
        if amend {
            // The first key named a new chord: that step lands here instead.
            // It named the chord already in force: this is the step.
            self.zone_stepped = if self.zone_stepped { self.walk.amend(to) } else { self.walk.go(to) };
            (self.voicing, self.bass_note) = self.before;
            self.revoice_silently();
            self.velocity = ev.data2;
            self.sound(ev.sample_offset, false, out);
        } else {
            self.before = (self.voicing, self.bass_note);
            self.zone_at = Some(now);
            self.zone_stepped = self.step(to, ev.data2, ev.sample_offset, false, out);
        }
    }

    /// One note-off: the chord stops with the last key up, unless latched.
    fn lift(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let bit = 1u128 << (ev.data1 & 0x7F);
        if self.held & bit == 0 {
            // A key the device never took — down before it was added.
            push(out, ev);
            return;
        }
        self.held &= !bit;
        self.zone &= !bit;
        if self.held == 0 && !self.latch {
            self.silence(ev.sample_offset, out);
        }
    }
}

/// The keys under `split` that name `triad` in the zone: its root in the
/// octave just below the split, and for a minor chord the minor third
/// above it — the root taken an octave lower when the third would reach
/// the split. What a click on the lattice plays.
#[must_use]
pub fn zone_keys(triad: Triad, split: u8) -> (u8, Option<u8>) {
    let split = split.clamp(24, 96);
    let mut root = split - 1 - (split - 1 + 12 - triad.root) % 12;
    if triad.minor && root + 3 >= split {
        root -= 12;
    }
    (root, triad.minor.then_some(root + 3))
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
        // The panel's cue first, its offs out through the chain.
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
            if self.held == 0 {
                self.silence(0, out);
            }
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
            if is_on(ev) && ev.data1 & 0x7F < self.split {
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
                    if j < SEEN_WORDS * 64 && is_on(ahead) && ahead.data1 & 0x7F < self.split {
                        early[j / 64] |= 1 << (j % 64);
                        keys |= 1 << (ahead.data1 & 0x7F);
                    }
                }
                self.press_zone(*ev, keys, out);
            } else if is_on(ev) {
                self.press_move(*ev, out);
            } else if is_off(ev) {
                self.lift(*ev, out);
            } else {
                push(out, *ev);
            }
        }
        for at in restarts.into_iter().flatten() {
            self.restart(at, out);
        }
        self.clock += u64::from(ctx.num_frames);
    }

    fn flush(&mut self, out: &mut Vec<MidiEvent>) {
        // The chord closes now and the keys are forgotten; the walk stays
        // where it is, and the offs the keys send later pass through,
        // closing nothing.
        self.silence(0, out);
        self.held = 0;
        self.zone = 0;
    }

    fn reset(&mut self) {
        self.sounding = 0;
        self.held = 0;
        self.zone = 0;
        self.revoice = false;
        self.release = false;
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
            TONNETZ_SPLIT_PARAM => f32::from(self.split),
            TONNETZ_START_PARAM => f32::from(self.start.index()),
            TONNETZ_LOW_PARAM => f32::from(self.low),
            TONNETZ_HIGH_PARAM => f32::from(self.high),
            TONNETZ_VOICING_PARAM => flag(self.spread == Spread::Open),
            TONNETZ_BASS_PARAM => self.bass as u8 as f32,
            TONNETZ_SEVENTHS_PARAM => flag(self.sevenths),
            TONNETZ_LATCH_PARAM => flag(self.latch),
            TONNETZ_TRAIL_PARAM => f32::from(self.trail),
            _ => 0.0,
        }
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        let before = self.get_parameter(index);
        let note = |lo: i32, hi: i32| (value.round() as i32).clamp(lo, hi) as u8;
        match index {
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
            TONNETZ_BASS_PARAM => {
                self.bass = match note(0, 2) {
                    0 => Bass::Off,
                    1 => Bass::Root,
                    _ => Bass::Lowest,
                }
            }
            TONNETZ_SEVENTHS_PARAM => self.sevenths = value >= 0.5,
            TONNETZ_LATCH_PARAM => {
                self.latch = value >= 0.5;
                // Latch off with the hands up: the chord it was keeping goes
                // now, as it would have at the release.
                self.release = !self.latch;
            }
            TONNETZ_TRAIL_PARAM => self.trail = note(0, walk::MAX_TRAIL as i32),
            _ => {}
        }
        let shapes = matches!(
            index,
            TONNETZ_LOW_PARAM | TONNETZ_HIGH_PARAM | TONNETZ_VOICING_PARAM | TONNETZ_BASS_PARAM | TONNETZ_SEVENTHS_PARAM
        );
        if shapes && (self.get_parameter(index) - before).abs() > f32::EPSILON {
            self.revoice = true;
        }
    }

    fn hand_keys(&self) -> HandKeys {
        HandKeys { chord: self.target(), pressed: self.held, fitted: self.moved }
    }

    fn walk_word(&self) -> u64 {
        self.walk.to_bits(self.sounding != 0)
    }
}

#[cfg(test)]
mod tests;
