//! The chordulator: the left hand names a chord, the right hand is fitted
//! to it.
//!
//! The keyboard splits the way an arranger keyboard's does. Below the
//! split, the left hand plays a chord with real fingers and the device
//! recognises it — the pitch classes held, the lowest key the bass, a
//! slash chord when that is not the root. A lone key is that key's major
//! triad, two keys a third or a sixth apart the triad they belong to; a
//! shape no chord name fits is taken as it is, its own notes the chord.
//! Letting go keeps the chord (hold), so the left hand is free between
//! changes.
//!
//! At and above the split, every note moves to the nearest note that fits
//! the chord — of its scale (the chord vocabulary's own: Am7 is A dorian),
//! or of the chord alone — keeping its octave, a tie going down, exactly as
//! the track's chord follow does. Before any chord, the right hand plays
//! as it came.
//!
//! A note keeps the pitch it started with until its key comes up: the note
//! book closes exactly the pitch each key opened, across any chord change.
//! The one exception is the moment both hands land together. Notes struck
//! together never arrive in a reliable order, so a right-hand note struck
//! up to [`CATCH_MS`] before the left hand's change is fitted to the new
//! chord — directly, when both land in one block (the left hand's change
//! then sounds with the right-hand note), and with an off and a fresh on
//! when the change comes a block later — and never waits: no note is ever
//! delayed.
//!
//! Recognition is one rotation and one table read (see
//! [`crate::chord_vocab::name_held`]), so the device runs on the audio
//! thread without allocating.

use phosphor_plugin::MidiEvent;

use super::book::{is_off, is_on, push, NoteBook};
use super::{HandKeys, MidiEffect, MidiFxContext};
use crate::chord_map::nearest_in;
use crate::chord_vocab::{name_held, rotate12, scale_mask, QUALITIES};
use crate::fx::FxParamInfo;

/// Panel words for the fit knob.
pub const FIT_LABELS: [&str; 2] = ["scale", "chords"];

/// Panel words for the left-hand knob.
pub const LEFT_LABELS: [&str; 2] = ["sounds", "silent"];

/// Panel words for the hold knob.
pub const HOLD_LABELS: [&str; 2] = ["off", "on"];

/// The split knob's index.
pub const CHORDULATOR_SPLIT_PARAM: usize = 0;
/// The fit knob's index: below 0.5 the chord's scale, above its own notes.
pub const CHORDULATOR_FIT_PARAM: usize = 1;
const P_SPLIT: usize = CHORDULATOR_SPLIT_PARAM;
const P_FIT: usize = CHORDULATOR_FIT_PARAM;
const P_LEFT: usize = 2;
const P_HOLD: usize = 3;

/// The chordulator's parameter table, exported for the panel.
pub const CHORDULATOR_PARAMS: [FxParamInfo; 4] = [
    // The chord device's split, range and default alike: one keyboard
    // posture for both left-hand devices.
    FxParamInfo { name: "split", unit: "", min: 24.0, max: 96.0, default: 60.0 },
    // 0 = the chord's scale, 1 = the chord's own notes.
    FxParamInfo { name: "fit", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    // 0 = the left hand sounds, 1 = it only names the chord.
    FxParamInfo { name: "left", unit: "", min: 0.0, max: 1.0, default: 0.0 },
    // 1 = the chord stays after the left hand lets go.
    FxParamInfo { name: "hold", unit: "", min: 0.0, max: 1.0, default: 1.0 },
];

/// How long before a left-hand change a right-hand note may have been
/// struck and still count as landing with it: two hands meant together
/// land this far apart and no further.
pub const CATCH_MS: f64 = 30.0;

/// The vocabulary's major and minor triads, by index — what one key and
/// what a third make.
const MAJOR: usize = 0;
const MINOR: usize = 1;

/// The chord the left hand is holding, as the fitting and the panel need
/// it. Small and `Copy`, for the audio thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    /// Pitch class of the root, 0 = C.
    pub root: u8,
    /// Pitch class of the lowest key held.
    pub bass: u8,
    /// Index into [`QUALITIES`], or `None` for a shape no name fits.
    pub quality: Option<usize>,
    /// The chord's tones as a mask of pitch classes, bit 0 = C.
    pub tones: u16,
    /// The scale it implies, the same way; a nameless shape's own tones.
    pub scale: u16,
}

impl Heard {
    /// Name the pitch classes `held` over `bass` — see the module notes for
    /// the one- and two-key rules. `held` must hold `bass`.
    #[must_use]
    pub fn recognise(held: u16, bass: u8) -> Self {
        let held = held & 0x0FFF;
        let named = match held.count_ones() {
            1 => Some((bass % 12, MAJOR)),
            2 => name_held(held, bass).or_else(|| third_of(held)),
            _ => name_held(held, bass),
        };
        match named {
            Some((root, quality)) => {
                let q = &QUALITIES[quality];
                Self {
                    root,
                    bass: bass % 12,
                    quality: Some(quality),
                    tones: scale_mask(root, q.intervals),
                    scale: scale_mask(root, q.scale),
                }
            }
            None => Self { root: bass % 12, bass: bass % 12, quality: None, tones: held, scale: held },
        }
    }

    /// What the panel reads: the chord packed in a word, with whether the
    /// left hand has let go of it. Zero is "no chord".
    #[must_use]
    pub fn to_bits(self, lifted: bool) -> u32 {
        let quality = self.quality.map_or(NAMELESS, |q| q as u32);
        PRESENT
            | u32::from(lifted) << 30
            | quality << 20
            | u32::from(self.bass) << 16
            | u32::from(self.root) << 12
            | u32::from(self.tones & 0x0FFF)
    }

    /// The chord a word holds and whether it is lifted, or `None` for zero.
    /// The scale is not carried in the word; it is worked out again from
    /// the quality the way [`Self::recognise`] works it out, so the panel
    /// shows the scale the right hand is being fitted to.
    #[must_use]
    pub fn from_bits(bits: u32) -> Option<(Self, bool)> {
        if bits & PRESENT == 0 {
            return None;
        }
        let root = ((bits >> 12) & 0xF) as u8 % 12;
        let quality = (bits >> 20) & 0x3F;
        let quality = (quality != NAMELESS).then_some(quality as usize).filter(|&q| q < QUALITIES.len());
        let tones = (bits & 0x0FFF) as u16;
        let heard = Self {
            root,
            bass: ((bits >> 16) & 0xF) as u8 % 12,
            quality,
            tones,
            scale: quality.map_or(tones, |q| scale_mask(root, QUALITIES[q].scale)),
        };
        Some((heard, bits & 1 << 30 != 0))
    }
}

const PRESENT: u32 = 1 << 31;
/// The quality field's "no name": six bits, past every quality.
const NAMELESS: u32 = 0x3F;
const _: () = assert!(QUALITIES.len() < NAMELESS as usize, "the vocabulary outgrew the panel word");

/// Two pitch classes a third apart — or a sixth, a third turned over — as
/// the triad on the lower of the third: C and E are C, A and C are Am.
fn third_of(held: u16) -> Option<(u8, usize)> {
    (0..12u8).filter(|&r| held & 1 << r != 0).find_map(|root| match rotate12(held, root) {
        0b1_0001 => Some((root, MAJOR)),
        0b1001 => Some((root, MINOR)),
        _ => None,
    })
}

/// The device.
pub struct Chordulator {
    split: u8,
    fit_chords: bool,
    left_silent: bool,
    hold: bool,
    /// Keys held below the split, as they were struck: a key keeps its
    /// side until it comes up, whatever the split does meanwhile.
    left: u128,
    /// The left-hand keys whose on went out to the instrument.
    left_sounding: u128,
    /// The right-hand keys held.
    right: u128,
    /// The pitch every sounding key — either hand's — is sounding. The
    /// left hand's keys sound as played, but they go through the book too:
    /// a right-hand note fitted onto a pitch the left hand holds sounds it
    /// once, and the left hand letting go does not cut it off.
    book: NoteBook,
    /// Each right-hand key's on as it came, and when it was struck in
    /// samples since the device started: what a late re-fit sounds again.
    struck: [MidiEvent; 128],
    struck_at: [u64; 128],
    chord: Option<Heard>,
    /// The left-hand keys that named `chord`, for the panel's keyboard.
    /// Meaningless while `chord` is `None`.
    voicing: u128,
    /// Samples since the device started, at the start of the block.
    clock: u64,
    /// [`CATCH_MS`] in samples.
    catch: u64,
}

impl Default for Chordulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Chordulator {
    /// A fresh device at its defaults. Builds the chord-shape table now,
    /// off the audio thread, so recognition there is a table read.
    #[must_use]
    pub fn new() -> Self {
        crate::chord_vocab::warm_shapes();
        let blank = MidiEvent { sample_offset: 0, status: 0x90, data1: 0, data2: 0 };
        Self {
            split: 60,
            fit_chords: false,
            left_silent: false,
            hold: true,
            left: 0,
            left_sounding: 0,
            right: 0,
            book: NoteBook::new(),
            struck: [blank; 128],
            struck_at: [0; 128],
            chord: None,
            voicing: 0,
            clock: 0,
            catch: catch_samples(48_000.0),
        }
    }

    /// The chord the left hand holds now, if any.
    #[must_use]
    pub fn heard(&self) -> Option<Heard> {
        self.chord
    }

    /// The pitch classes a right-hand note is fitted to: none before any
    /// chord, which leaves every note alone.
    fn fit_mask(&self) -> u16 {
        self.chord.map_or(0, |c| if self.fit_chords { c.tones } else { c.scale })
    }

    /// Whether `ev` is the left hand's: an on below the split from a key
    /// not already sounding on the right, or the off of a key struck there.
    fn is_left(&self, ev: &MidiEvent) -> bool {
        let key = ev.data1 & 0x7F;
        if is_on(ev) {
            self.left & 1 << key != 0 || (key < self.split && self.book.pitch_of(key).is_none())
        } else {
            is_off(ev) && self.left & 1 << key != 0
        }
    }

    /// One left-hand event: through to the instrument unless the left hand
    /// is silent, and a struck key names the chord again.
    fn play_left(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let bit = 1u128 << (ev.data1 & 0x7F);
        if is_on(&ev) {
            self.left |= bit;
            if !self.left_silent {
                self.left_sounding |= bit;
                self.book.open(ev, ev.data1 & 0x7F, out);
            }
            self.recognise(ev.sample_offset, out);
            return;
        }
        // A key's off goes where its on went, whatever the knob says now.
        self.left &= !bit;
        if self.left_sounding & bit != 0 {
            self.left_sounding &= !bit;
            self.book.close(ev, out);
        }
        // Lifting a finger never renames the chord — a chord rolled off
        // would walk down through every shape on the way. All the way up,
        // hold keeps it or it is gone.
        if self.left == 0 && !self.hold {
            self.chord = None;
        }
    }

    /// Name what the left hand holds, and re-fit any right-hand note that
    /// was struck with the change.
    fn recognise(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        let bass = self.left.trailing_zeros() as u8;
        let mut held = 0u16;
        // A walk over the held keys only — ten fingers at most — on a
        // left-hand key, never per sample.
        let mut keys = self.left;
        while keys != 0 {
            held |= 1 << (keys.trailing_zeros() % 12);
            keys &= keys - 1;
        }
        let before = self.fit_mask();
        self.chord = Some(Heard::recognise(held, bass));
        self.voicing = self.left;
        if self.fit_mask() != before {
            self.catch_up(offset, out);
        }
    }

    /// The right-hand notes struck within [`CATCH_MS`] before now, moved
    /// onto the chord that has just arrived: the book closes each one's
    /// old pitch and opens the new, at this moment. Only notes whose pitch
    /// actually changes are touched.
    fn catch_up(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        let now = self.clock + u64::from(offset);
        let mask = self.fit_mask();
        let mut keys = self.right;
        while keys != 0 {
            let key = keys.trailing_zeros() as u8;
            keys &= keys - 1;
            if now.saturating_sub(self.struck_at[usize::from(key)]) > self.catch {
                continue;
            }
            let pitch = nearest_in(key, mask);
            if self.book.pitch_of(key) != Some(pitch) {
                let on = MidiEvent { sample_offset: offset, ..self.struck[usize::from(key)] };
                self.book.open(on, pitch, out);
            }
        }
    }

    /// One right-hand on, fitted to the chord in force.
    fn play_right(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        self.right |= 1 << key;
        self.struck[usize::from(key)] = ev;
        self.struck_at[usize::from(key)] = self.clock + u64::from(ev.sample_offset);
        self.book.open(ev, nearest_in(key, self.fit_mask()), out);
    }

    /// Everything forgotten: no keys, no chord.
    fn clear(&mut self) {
        self.left = 0;
        self.left_sounding = 0;
        self.right = 0;
        self.chord = None;
        self.book = NoteBook::new();
    }
}

fn catch_samples(sample_rate: f64) -> u64 {
    (CATCH_MS / 1000.0 * sample_rate).round() as u64
}

/// The most events one block can hold, as a bitset of which were taken
/// early: the layer's own buffer size.
const SEEN_WORDS: usize = super::MIDI_FX_EVENT_CAPACITY / 64;

impl MidiEffect for Chordulator {
    fn name(&self) -> &'static str {
        "chordulator"
    }

    fn init(&mut self, sample_rate: f64, _max_block: usize) {
        self.catch = catch_samples(sample_rate);
    }

    fn process(&mut self, input: &[MidiEvent], out: &mut Vec<MidiEvent>, ctx: &MidiFxContext) {
        // Left-hand ons taken ahead of their turn, so they are not taken
        // twice.
        let mut early = [0u64; SEEN_WORDS];
        let taken = |early: &[u64; SEEN_WORDS], i: usize| i < SEEN_WORDS * 64 && early[i / 64] & 1 << (i % 64) != 0;
        for (i, ev) in input.iter().enumerate() {
            if taken(&early, i) {
                continue;
            }
            if self.is_left(ev) {
                self.play_left(*ev, out);
            } else if is_on(ev) {
                // Both hands struck together arrive in no reliable order:
                // the left hand's ons that land with this note — up to the
                // catch window after it, in this block — name the chord
                // first, so the note is fitted to the chord it was played
                // with and never sounds the old one. The look ahead stops
                // at any off for a held key, either hand's: a left key
                // released before it is struck would be lost, and a
                // right-hand note re-fitted after its own off would never
                // close. It runs only on a right-hand on and only to the
                // catch horizon, so a block of n events costs at most n²
                // steps — bounded by the layer's event capacity, and a
                // handful in any block a player can make.
                let horizon = u64::from(ev.sample_offset) + self.catch;
                for (j, ahead) in input.iter().enumerate().skip(i + 1) {
                    let held_right = self.right & 1 << (ahead.data1 & 0x7F) != 0;
                    if u64::from(ahead.sample_offset) > horizon || (is_off(ahead) && (held_right || self.is_left(ahead))) {
                        break;
                    }
                    if j < SEEN_WORDS * 64 && is_on(ahead) && self.is_left(ahead) {
                        early[j / 64] |= 1 << (j % 64);
                        // Taken now, it lands now: the left hand's change
                        // and whatever it re-fits sound at this note's
                        // moment, so everything this block writes comes
                        // out in time order and the book's count of each
                        // pitch is the count the instrument sees.
                        self.play_left(MidiEvent { sample_offset: ev.sample_offset, ..*ahead }, out);
                    }
                }
                self.play_right(*ev, out);
            } else if is_off(ev) {
                self.right &= !(1 << (ev.data1 & 0x7F));
                self.book.close(*ev, out);
            } else {
                push(out, *ev);
            }
        }
        self.clock += u64::from(ctx.num_frames);
    }

    fn flush(&mut self, out: &mut Vec<MidiEvent>) {
        // Both hands' pitches close now; the offs the keys send later reach
        // the instrument as they are, closing nothing.
        self.book.flush(out);
        self.clear();
    }

    fn reset(&mut self) {
        self.clear();
        self.clock = 0;
    }

    fn parameter_count(&self) -> usize {
        CHORDULATOR_PARAMS.len()
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        CHORDULATOR_PARAMS.get(index).copied()
    }

    fn get_parameter(&self, index: usize) -> f32 {
        match index {
            P_SPLIT => f32::from(self.split),
            P_FIT => f32::from(u8::from(self.fit_chords)),
            P_LEFT => f32::from(u8::from(self.left_silent)),
            P_HOLD => f32::from(u8::from(self.hold)),
            _ => 0.0,
        }
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        match index {
            P_SPLIT => self.split = (value.round() as i32).clamp(24, 96) as u8,
            P_FIT => self.fit_chords = value >= 0.5,
            P_LEFT => self.left_silent = value >= 0.5,
            P_HOLD => {
                self.hold = value >= 0.5;
                // Hold turned off with the hand already up: the chord it
                // was keeping goes now, as it would have at the release.
                if !self.hold && self.left == 0 {
                    self.chord = None;
                }
            }
            _ => {}
        }
    }

    fn left_hand(&self) -> u32 {
        self.chord.map_or(0, |c| c.to_bits(self.left == 0))
    }

    fn hand_keys(&self) -> HandKeys {
        // The right hand's fitted pitches from the book: a walk over the
        // keys it holds only, one step a key — a handful from a player,
        // never more than the 128 there are.
        let mut fitted = 0u128;
        let mut keys = self.right;
        while keys != 0 {
            let key = keys.trailing_zeros() as u8;
            keys &= keys - 1;
            if let Some(pitch) = self.book.pitch_of(key) {
                fitted |= 1 << pitch;
            }
        }
        HandKeys { chord: if self.chord.is_some() { self.voicing } else { 0 }, pressed: self.left | self.right, fitted }
    }
}

#[cfg(test)]
mod tests;
