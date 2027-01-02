//! More than one note at once: a chord, a pad, two voices. Tune follows
//! one voice, and a correction read off a chord is garbage — the detector
//! finds a period somewhere between the notes, or none — so it passes a
//! chord through untouched, and says so.
//!
//! The evidence is in the detector's own clarity. A voice is either clearly
//! periodic (a note) or not periodic at all (a breath, a consonant). A
//! chord is loud and half periodic: its notes share no short period, so
//! the best lag the detector finds matches only in part. Loud hops that
//! are half periodic count towards a chord, clear ones against; a score
//! over a quarter of a second decides, with a gap between on and off so it
//! does not flicker. Quiet hops leave it where it was, so silence changes
//! nothing — what the effect's rest needs.

use crate::pitch::Reading;

/// A hop this loud (mean square, about −40 dBFS RMS) is heard at all.
const LOUD: f64 = 1.0e-4;
/// A voiced reading at least this clear is one note; anything between the
/// floor and that, a chord's half-periodic blur; under the floor, noise.
/// Measured on the synthetic singers, 96 % of a voice's loud hops read
/// 0.9 or clearer, against 1 % of a three-note pad's.
const ONE_NOTE: f64 = 0.9;
const BLUR_FLOOR: f64 = 0.2;
/// The score's steps a hop: up slowly, so the blur at a voice's note
/// changes — a few dozen hops — never adds up to a chord; down quickly,
/// at the first clear note.
const UP: f64 = 0.015;
const DOWN: f64 = 0.1;
/// On above, off below.
const ON: f64 = 0.6;
const OFF: f64 = 0.3;

#[derive(Debug, Clone, Default)]
pub(super) struct Chords {
    score: f64,
    on: bool,
}

impl Chords {
    /// One hop: its mean-square level and the detector's reading. Answers
    /// whether a chord is sounding.
    pub fn hear(&mut self, energy: f64, reading: Reading) -> bool {
        if energy >= LOUD {
            let clear = reading.hz.is_some() && reading.clarity >= ONE_NOTE;
            if clear {
                self.score -= self.score * DOWN;
            } else if reading.clarity > BLUR_FLOOR {
                self.score += (1.0 - self.score) * UP;
            }
            self.on = if self.on { self.score > OFF } else { self.score > ON };
        }
        self.on
    }

    /// Whether a chord is sounding.
    pub fn on(&self) -> bool {
        self.on
    }
}
