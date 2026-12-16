//! The ruler's chord row: the edits that live on the chord track rather
//! than the tempo map — each the shared row edit from the parent module
//! with [`ChordPoint`] as its kind — and the two things only this row
//! does: learning a chord from the keyboard and stamping a saved
//! progression.

use phosphor_core::tempo_map::TempoMap;

use super::{at_words, carry, count_replaced, index_at, lay, lift, put, remove, RulerClip};
use crate::chords::{identify, Chord, ChordPoint, ChordTrack};
use crate::progressions::UserProgression;

/// The index of the chord point exactly at `tick`.
#[must_use]
pub fn chord_index_at(track: &ChordTrack, tick: i64) -> Option<usize> {
    index_at::<ChordPoint>(track, tick)
}

/// `a`: the chord at `tick` set — a new point there, or the one there
/// given the new chord.
#[must_use]
pub fn set_chord(track: &ChordTrack, tick: i64, chord: Option<Chord>) -> ChordTrack {
    put(track, ChordPoint { tick, chord }, |there, new| *there = new)
}

/// `d`: the chord at `tick` taken out; the one before it carries on.
pub fn delete_chord(track: &ChordTrack, tick: i64) -> Result<ChordTrack, String> {
    remove::<ChordPoint>(track, tick)
}

/// h/l with a chord held: its start carried to `to`, never past the chords
/// either side of it.
pub fn move_chord(track: &ChordTrack, map: &TempoMap, from: i64, to: i64) -> Result<ChordTrack, String> {
    carry::<ChordPoint>(track, map, from, to)
}

/// Where the chord starting at `at` ends: the next point's tick, or `None`
/// when it is the last and lasts to the end of the song.
#[must_use]
pub fn chord_end(track: &ChordTrack, at: i64) -> Option<i64> {
    let index = chord_index_at(track, at)?;
    track.points().get(index + 1).map(|p| p.tick)
}

/// H/L with a chord held: its end moved to `end`. A chord lasts until the
/// next one, so this moves the next one's start — never past the chord
/// after that — and the last chord gets a "no chord" at `end` to stop on.
pub fn set_chord_end(track: &ChordTrack, map: &TempoMap, at: i64, end: i64) -> Result<ChordTrack, String> {
    let index = chord_index_at(track, at).ok_or("no chord here")?;
    if end <= at {
        return Err("a chord lasts at least one step \u{00b7} d deletes it".to_string());
    }
    let mut points = track.points().to_vec();
    match points.get(index + 1).map(|p| p.tick) {
        Some(_) => {
            if let Some(after) = points.get(index + 2).filter(|p| end >= p.tick) {
                return Err(format!("another chord at {}", at_words(map, after.tick)));
            }
            points[index + 1].tick = end;
        }
        None => points.push(ChordPoint { tick: end, chord: None }),
    }
    Ok(track.with_points(points))
}

/// `y`: the chord under the cursor, or — on none, with the loop brace on —
/// every chord inside the brace.
#[must_use]
pub fn copy_chords(track: &ChordTrack, cursor: i64, brace: Option<(i64, i64)>) -> Option<RulerClip> {
    let span = match chord_index_at(track, cursor) {
        Some(_) => (cursor, cursor + 1),
        None => brace?,
    };
    Some(RulerClip::Chords(lift(track, span)?))
}

/// How many chords `paste_chords` at `at` would land on top of.
#[must_use]
pub fn chords_replaced(track: &ChordTrack, points: &[ChordPoint], at: i64) -> usize {
    count_replaced(track, points, at)
}

/// `p`: copied chords laid down from `at`, replacing any on their ticks.
#[must_use]
pub fn paste_chords(track: &ChordTrack, points: &[ChordPoint], at: i64) -> ChordTrack {
    lay(track, points, at)
}

/// The words for a chord point: "Cm7 at bar 3", "N.C. at bar 9.3".
#[must_use]
pub fn chord_words(map: &TempoMap, point: &ChordPoint) -> String {
    format!("{} at {}", point.name(), at_words(map, point.tick))
}

// ── Learning ──

/// `r` on the chord row: the keys held, and every key of the gesture they
/// belong to — kept after the hand comes up, so Enter takes the chord just
/// played as readily as the one still held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChordLearn {
    held: Vec<u8>,
    heard: Vec<u8>,
}

impl ChordLearn {
    /// A key went down. The first key after the hand was lifted begins a
    /// new chord.
    pub fn note_on(&mut self, note: u8) {
        if self.held.is_empty() {
            self.heard.clear();
        }
        if !self.held.contains(&note) {
            self.held.push(note);
        }
        if !self.heard.contains(&note) {
            self.heard.push(note);
        }
    }

    pub fn note_off(&mut self, note: u8) {
        self.held.retain(|&n| n != note);
    }

    /// Whether any key has been played yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.heard.is_empty()
    }

    /// The chord the gesture names, if it names one.
    #[must_use]
    pub fn chord(&self) -> Option<Chord> {
        identify(&self.heard)
    }
}

// ── Stamping ──

/// A progression `P` can stamp: its name and its chords, named.
#[derive(Debug, Clone, PartialEq)]
pub struct Stampable {
    pub name: String,
    pub chords: Vec<Chord>,
}

/// `P`'s pick: the progressions on offer, the one under the cursor, and the
/// key it goes down in.
#[derive(Debug, Clone, PartialEq)]
pub struct StampPick {
    pub list: Vec<Stampable>,
    pub index: usize,
    /// The major key's tonic, as a pitch class: the progressions are
    /// written in C and move up this far.
    pub key: u8,
}

impl StampPick {
    /// The pick over `list`, on its first, in the key on `tonic`; `None`
    /// when there is nothing to stamp.
    #[must_use]
    pub fn new(list: Vec<Stampable>, tonic: u8) -> Option<Self> {
        (!list.is_empty()).then_some(Self { list, index: 0, key: tonic % 12 })
    }

    #[must_use]
    pub fn current(&self) -> &Stampable {
        &self.list[self.index.min(self.list.len() - 1)]
    }

    /// j/k: the next or previous progression, round the end.
    pub fn step(&mut self, forward: bool) {
        let n = self.list.len();
        self.index = if forward { (self.index + 1) % n } else { (self.index + n - 1) % n };
    }

    /// h/l: the key a semitone down or up.
    pub fn step_key(&mut self, up: bool) {
        self.key = (self.key + if up { 1 } else { 11 }) % 12;
    }

    /// The progression under the cursor, in the chosen key.
    #[must_use]
    pub fn chords(&self) -> Vec<Chord> {
        self.chords_of(self.index)
    }

    /// Progression `index` of the list, in the chosen key.
    #[must_use]
    pub fn chords_of(&self, index: usize) -> Vec<Chord> {
        self.list.get(index).map_or_else(Vec::new, |p| p.chords.iter().map(|c| c.in_key(self.key, self.key)).collect())
    }

    /// Progression `index`'s chords as a line: "Gm9 C13 Fmaj9".
    #[must_use]
    pub fn line_of(&self, index: usize) -> String {
        self.chords_of(index).iter().map(Chord::name).collect::<Vec<_>>().join(" ")
    }

    /// "2-5-1 in F: Gm9 C13 Fmaj9".
    #[must_use]
    pub fn words(&self) -> String {
        format!("{} in {}: {}", self.current().name, crate::chords::key_name(self.key), self.line_of(self.index))
    }
}

/// Every progression `P` can stamp: the chord device's factory bank, spelled
/// in C, then the player's own library — the same bank the device's prog
/// knob and progression editor read.
#[must_use]
pub fn stampable(library: &[UserProgression]) -> Vec<Stampable> {
    use phosphor_core::midi_fx::{factory_progression, PROG_LABELS};
    let named = |wire: &[phosphor_core::midi_fx::UserChord]| -> Vec<Chord> {
        wire.iter().filter_map(|c| Chord::from_user(c, 0)).collect()
    };
    let factory = (0..).map_while(|i| Some((PROG_LABELS.get(i)?, factory_progression(i)?)));
    factory
        .map(|(name, wire)| Stampable { name: (*name).to_string(), chords: named(&wire) })
        .chain(library.iter().map(|p| Stampable { name: p.name.clone(), chords: named(&p.wire_chords()) }))
        .filter(|s| !s.chords.is_empty())
        .collect()
}

/// `chords` stamped from `at`, a bar each, replacing whatever chords were
/// in that stretch; the chord in force after it is put back where the
/// stamp ends. Returns the new track, where the stamp ends, and how many
/// chords it replaced.
#[must_use]
pub fn stamp(track: &ChordTrack, map: &TempoMap, chords: &[Chord], at: i64) -> (ChordTrack, i64, usize) {
    let mut ticks = Vec::with_capacity(chords.len());
    let mut tick = at;
    for _ in chords {
        ticks.push(tick);
        tick += map.signature_at(tick).bar_ticks();
    }
    let end = tick;
    let replaced = track.points().iter().filter(|p| p.tick >= at && p.tick < end).count();
    let mut next = track.clone();
    next.clear(at, end);
    let laid: Vec<ChordPoint> =
        ticks.iter().zip(chords).map(|(&t, &c)| ChordPoint { tick: t - at, chord: Some(c) }).collect();
    next.lay(&laid, at);
    (next, end, replaced)
}
