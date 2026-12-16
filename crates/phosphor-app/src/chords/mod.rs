//! The chord track: one lane of chords along the song that other tracks
//! can follow.
//!
//! A chord sits on a bar or beat and lasts until the next one; "no chord"
//! (`N.C.`) is a point like any other, which is how a chord is made to end
//! before the next begins. Everything here is UI-free: the chords, their
//! names both ways, and the engine's form of them — a
//! [`phosphor_core::chord_map::ChordMap`] built once per edit and handed to
//! the audio thread behind an `Arc`, the tempo map's road.
//!
//! In the session each chord is stored by its name, so a `.phos` file reads
//! as a lead sheet and a vocabulary that grows never re-numbers anything.

use phosphor_core::chord_map::{ChordMap, ChordTones};
use phosphor_core::midi_fx::{UserChord, LEARNED_QUALITY, QUALITIES as DEVICE_QUALITIES};
use serde::{Deserialize, Serialize};

mod parse;
pub mod vocab;

pub use parse::{identify, parse};
use vocab::QUALITIES;

/// One chord: a root, a quality from the vocabulary, and a bass of its own
/// when it is a slash chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    /// Pitch class, 0 = C.
    pub root: u8,
    /// Index into [`vocab::QUALITIES`].
    pub quality: usize,
    /// A slash chord's bass pitch class; `None` when the root is the bass.
    pub bass: Option<u8>,
    /// Spelled with flats: kept from how it was typed, so `Bbmaj7` reads
    /// back as `Bbmaj7`.
    pub flats: bool,
}

/// How a root is spelled when nobody typed it: the flats a lead sheet uses
/// for D♭ E♭ A♭ B♭, the sharp for F♯.
#[must_use]
pub fn flat_by_default(pitch_class: u8) -> bool {
    matches!(pitch_class % 12, 1 | 3 | 8 | 10)
}

impl Chord {
    /// The chord's name, the way Phosphor writes it: `Cm7`, `Bbmaj7`,
    /// `C/E`.
    #[must_use]
    pub fn name(&self) -> String {
        use phosphor_midi::note::pitch_class_spelled;
        let mut name = format!("{}{}", pitch_class_spelled(self.root, self.flats), QUALITIES[self.quality].suffix);
        if let Some(bass) = self.bass {
            name.push('/');
            name.push_str(pitch_class_spelled(bass, self.flats));
        }
        name
    }

    /// The pitch classes the audio thread works with.
    #[must_use]
    pub fn tones(&self) -> ChordTones {
        let quality = &QUALITIES[self.quality];
        ChordTones::new(self.root, self.bass.unwrap_or(self.root), quality.intervals, quality.scale)
    }

    /// A chord from a progression's wire form, its root `transpose`
    /// semitones up — named by the shape it sounds, so a stamped `Dm9` is
    /// the same chord as a typed one. `None` for a shape no name fits.
    #[must_use]
    pub fn from_user(chord: &UserChord, transpose: u8) -> Option<Self> {
        let root = (i16::from(chord.root) + i16::from(transpose)).rem_euclid(12) as u8;
        let intervals: Vec<i16> = if chord.quality == LEARNED_QUALITY {
            chord.custom[..usize::from(chord.custom_len)].iter().map(|&i| i16::from(i)).collect()
        } else {
            DEVICE_QUALITIES
                .get(usize::from(chord.quality))
                .map(|(_, iv)| iv.iter().map(|&i| i as i16).collect())
                .unwrap_or_default()
        };
        let mut notes: Vec<u8> = intervals.iter().map(|&i| (48 + i16::from(root) + i).clamp(0, 127) as u8).collect();
        if chord.bass >= 0 {
            let bass = (i16::from(chord.bass) + i16::from(transpose)).rem_euclid(12) as u8;
            notes.push(24 + bass);
        }
        identify(&notes)
    }
}

/// A point on the chord track: a chord, or "no chord", from `tick` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordPoint {
    pub tick: i64,
    pub chord: Option<Chord>,
}

impl ChordPoint {
    /// The name the ruler shows and the session stores: the chord's, or
    /// `N.C.`.
    #[must_use]
    pub fn name(&self) -> String {
        self.chord.map_or_else(|| "N.C.".to_string(), |c| c.name())
    }
}

/// The song's chords, in order of position, never two on one tick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChordTrack {
    points: Vec<ChordPoint>,
}

impl ChordTrack {
    /// A track from points in any order; two on one tick keep the later.
    #[must_use]
    pub fn new(mut points: Vec<ChordPoint>) -> Self {
        points.sort_by_key(|p| p.tick);
        let mut kept: Vec<ChordPoint> = Vec::with_capacity(points.len());
        for p in points {
            match kept.last_mut() {
                Some(last) if last.tick == p.tick => *last = p,
                _ => kept.push(p),
            }
        }
        Self { points: kept }
    }

    #[must_use]
    pub fn points(&self) -> &[ChordPoint] {
        &self.points
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The point in force at `tick` — the last at or before it.
    #[must_use]
    pub fn in_force(&self, tick: i64) -> Option<&ChordPoint> {
        let after = self.points.partition_point(|p| p.tick <= tick);
        after.checked_sub(1).map(|i| &self.points[i])
    }

    /// The chord sounding at `tick`, if any.
    #[must_use]
    pub fn chord_at(&self, tick: i64) -> Option<Chord> {
        self.in_force(tick).and_then(|p| p.chord)
    }

    /// `[start, end)` as a slab of time: the chords that begin inside it,
    /// ticks from `start`, led by whatever is in force at `start` so the
    /// slab carries its own harmony from its first beat. What the loop
    /// brace's section copy lifts.
    #[must_use]
    pub fn lift(&self, start: i64, end: i64) -> Vec<ChordPoint> {
        let mut lifted: Vec<ChordPoint> = self
            .points
            .iter()
            .filter(|p| p.tick >= start && p.tick < end)
            .map(|p| ChordPoint { tick: p.tick - start, ..*p })
            .collect();
        if lifted.first().is_none_or(|p| p.tick > 0) {
            if let Some(in_force) = self.in_force(start) {
                lifted.insert(0, ChordPoint { tick: 0, chord: in_force.chord });
            }
        }
        lifted
    }

    /// `[start, end)` emptied of chords without moving anything outside
    /// it: "no chord" from `start`, and whatever was in force at `end` put
    /// back there, so the song after the span still hears what it did.
    pub fn clear(&mut self, start: i64, end: i64) {
        let at_end = self.in_force(end).copied();
        let had_any = self.in_force(start).is_some() || self.points.iter().any(|p| p.tick >= start && p.tick < end);
        self.points.retain(|p| p.tick < start || p.tick >= end);
        if had_any {
            self.points.push(ChordPoint { tick: start, chord: None });
        }
        if let Some(p) = at_end.filter(|p| p.tick < end) {
            self.points.push(ChordPoint { tick: end, chord: p.chord });
        }
        *self = Self::new(std::mem::take(&mut self.points));
    }

    /// `lifted` (ticks from 0) laid at `at`, each replacing any chord on
    /// its tick.
    pub fn lay(&mut self, lifted: &[ChordPoint], at: i64) {
        let mut points = std::mem::take(&mut self.points);
        points.extend(lifted.iter().map(|p| ChordPoint { tick: p.tick + at, ..*p }));
        *self = Self::new(points);
    }

    /// The audio thread's form.
    #[must_use]
    pub fn to_engine(&self) -> ChordMap {
        ChordMap::new(self.points.iter().map(|p| (p.tick, p.chord.map(|c| c.tones()))).collect())
    }

    /// As the session stores it.
    #[must_use]
    pub fn to_session(&self) -> Vec<SessionChord> {
        self.points.iter().map(|p| SessionChord { tick: p.tick, chord: p.name() }).collect()
    }

    /// From the session. A name this build cannot read becomes "no chord"
    /// at its place rather than vanishing, so the song's shape survives.
    #[must_use]
    pub fn from_session(saved: &[SessionChord]) -> Self {
        Self::new(
            saved
                .iter()
                .map(|s| ChordPoint { tick: s.tick, chord: parse(&s.chord).ok().flatten() })
                .collect(),
        )
    }
}

/// A chord as the `.phos` file holds it: where, and its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionChord {
    pub tick: i64,
    pub chord: String,
}

#[cfg(test)]
mod tests;
