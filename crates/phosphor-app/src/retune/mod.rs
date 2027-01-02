//! The take editor's model: a recorded take's notes, as found and as the
//! player has moved them — kept on the audio clip, saved with the song, and
//! sung into what the clip plays.
//!
//! The take itself is never touched. Its notes are heard once
//! ([`analyses`]), and a clip whose notes have been moved plays a render of
//! the take with them moved ([`phosphor_dsp::retune::render`]), made beside
//! the song the way a stretched clip's is (`crate::stretch`): asked for
//! when the notes change, played once it lands, the original played until
//! then. The take away from every moved note renders as sung, to the bit.
//!
//! Every edit here is a plain function of the notes and a range of them,
//! so a key, a click and a card all go one road, and an undo step is the
//! clip as it was.

pub mod analyses;
pub mod correct;
pub mod key;
pub mod session;
#[cfg(test)]
mod tests;

use std::hash::{Hash, Hasher};
use std::ops::Range;

use phosphor_dsp::retune::{Analysis, Contour, Detected, Edit};

/// The furthest a note moves from where it was sung, cents either way:
/// two octaves.
pub const MOST_CENTS: f64 = 2_400.0;

/// A pitch held to a hundredth of a cent, as a semitone's fraction: finer
/// than anyone hears, and a number with few enough digits that the song
/// file gives back exactly what it was given — so a reopened song's notes
/// are the notes, and their render is the render.
fn settled_pitch(midi: f64) -> f64 {
    (midi * 10_000.0).round() / 10_000.0
}

/// A move held to a hundredth of a cent, for the same reason.
fn settled_cents(cents: f64) -> f64 {
    ((cents * 100.0).round() / 100.0).clamp(-MOST_CENTS, MOST_CENTS)
}

/// One note of a take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchNote {
    /// Its frames of the take: the first, and one past the last.
    pub start: u64,
    pub end: u64,
    /// The pitch it was sung round, a MIDI number with cents.
    pub centre: f64,
    /// How far the player moved it, cents.
    pub cents: f64,
    /// How much of its drift and vibrato is kept: 1 as sung, 0 flat.
    pub drift: f64,
    /// Whether its formants stay where they were sung.
    pub formant: bool,
}

impl PitchNote {
    /// A note as found: where it was sung, nothing moved.
    #[must_use]
    pub fn found(start: u64, end: u64, centre: f64) -> Self {
        Self { start, end, centre: settled_pitch(centre), cents: 0.0, drift: 1.0, formant: true }
    }

    /// Moved to `cents` from where it was sung.
    #[must_use]
    pub fn moved_to(self, cents: f64) -> Self {
        Self { cents: settled_cents(cents), ..self }
    }

    /// Moved `amount` of the way (0 to 1) from where it was sung onto
    /// `note`.
    #[must_use]
    pub fn onto(self, note: i32, amount: f64) -> Self {
        self.moved_to((f64::from(note) - self.centre) * 100.0 * amount)
    }

    /// Where it sounds now, a MIDI number with cents.
    #[must_use]
    pub fn pitch(&self) -> f64 {
        self.centre + self.cents / 100.0
    }

    /// Whether it sounds any different from the take.
    #[must_use]
    pub fn is_moved(&self) -> bool {
        self.edit().is_edit()
    }

    /// As the renderer takes it.
    #[must_use]
    pub fn edit(&self) -> Edit {
        Edit { start: self.start, end: self.end, centre: self.centre, cents: self.cents, drift: self.drift, formant: self.formant }
    }

    /// What it was sung as: nothing moved, the same frames.
    #[must_use]
    pub fn as_sung(&self) -> Self {
        Self::found(self.start, self.end, self.centre)
    }

    /// What a paste carries, and how: see [`TakeNotes::paste`].
    fn treated_like(self, from: &Self, with_move: bool) -> Self {
        let cents = if with_move { from.cents } else { self.cents };
        Self { cents, drift: from.drift, formant: from.formant, ..self }
    }
}

/// The notes of one take of a clip, by the take's place in the clip's
/// stack. A take of chords has one note, the whole take, that moves whole.
#[derive(Debug, Clone, PartialEq)]
pub struct TakeNotes {
    pub take: usize,
    pub chords: bool,
    pub notes: Vec<PitchNote>,
}

impl TakeNotes {
    /// The notes `analysis` found in take `take`, `frames` long, nothing
    /// moved.
    #[must_use]
    pub fn found(take: usize, analysis: &Analysis, frames: u64) -> Self {
        let notes = if analysis.chords {
            vec![PitchNote::found(0, frames, 0.0)]
        } else {
            analysis.notes.iter().map(|d: &Detected| PitchNote::found(d.start, d.end, d.centre)).collect()
        };
        Self { take, chords: analysis.chords, notes }
    }

    /// Whether any note sounds different from the take.
    #[must_use]
    pub fn is_moved(&self) -> bool {
        self.notes.iter().any(PitchNote::is_moved)
    }

    /// The notes that sound different, as the renderer takes them.
    #[must_use]
    pub fn edits(&self) -> Vec<Edit> {
        self.notes.iter().filter(|n| n.is_moved()).map(PitchNote::edit).collect()
    }

    /// A number that changes whenever what the notes sing does: what a
    /// render of them is keyed by.
    #[must_use]
    pub fn digest(&self) -> u64 {
        // Walked, not collected: the once-a-frame pass over the song asks
        // for it on every clip with moved notes.
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.chords.hash(&mut hasher);
        for n in self.notes.iter().filter(|n| n.is_moved()) {
            (n.start, n.end, n.centre.to_bits(), n.cents.to_bits(), n.drift.to_bits(), n.formant).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// `range` held to the notes there are.
    fn held(&self, range: Range<usize>) -> Range<usize> {
        range.start.min(self.notes.len())..range.end.min(self.notes.len())
    }

    /// Move the notes in `range` by `cents`, each held within
    /// [`MOST_CENTS`] of where it was sung.
    pub fn move_by(&mut self, range: Range<usize>, cents: f64) {
        let range = self.held(range);
        for n in &mut self.notes[range] {
            *n = n.moved_to(n.cents + cents);
        }
    }

    /// The drift of the notes in `range` a step on: kept, half, flat, and
    /// round again — from the first note's. Answers the drift now.
    pub fn step_drift(&mut self, range: Range<usize>) -> f64 {
        let range = self.held(range);
        let next = next_drift(self.notes.get(range.start).map_or(1.0, |n| n.drift));
        for n in &mut self.notes[range] {
            n.drift = next;
        }
        next
    }

    /// Keep or move the formants of the notes in `range`: the other way
    /// from the first note's. Answers whether they are kept now.
    pub fn toggle_formant(&mut self, range: Range<usize>) -> bool {
        let range = self.held(range);
        let keep = !self.notes.get(range.start).is_some_and(|n| n.formant);
        for n in &mut self.notes[range] {
            n.formant = keep;
        }
        keep
    }

    /// The notes in `range` back as they were sung.
    pub fn reset(&mut self, range: Range<usize>) {
        let range = self.held(range);
        for n in &mut self.notes[range] {
            *n = n.as_sung();
        }
    }

    /// `from`'s treatment — its drift and formant, and with `with_move` its
    /// move too — onto the notes in `range`.
    pub fn paste(&mut self, range: Range<usize>, from: &PitchNote, with_move: bool) {
        let range = self.held(range);
        for n in &mut self.notes[range] {
            *n = n.treated_like(from, with_move);
        }
    }

    /// Cut note `index` in two at frame `at`, each half keeping the note's
    /// treatment and centred on its own pitch as `contour` heard it.
    /// Answers whether it was cut: a cut must leave both halves a note.
    pub fn split(&mut self, index: usize, at: u64, contour: &Contour) -> bool {
        let Some(&note) = self.notes.get(index) else { return false };
        let least = (SHORTEST_S * contour.rate) as u64;
        if self.chords || at < note.start + least || at + least > note.end {
            return false;
        }
        let centre = |a, b| phosphor_dsp::retune::centre_between(contour, a, b).map_or(note.centre, settled_pitch);
        let first = PitchNote { end: at, centre: centre(note.start, at), ..note };
        let second = PitchNote { start: at, centre: centre(at, note.end), ..note };
        self.notes.splice(index..=index, [first, second]);
        true
    }

    /// Join the notes in `range` into one, centred on the pitch `contour`
    /// heard across them, with the first note's treatment. Answers whether
    /// anything was joined.
    pub fn join(&mut self, range: Range<usize>, contour: &Contour) -> bool {
        let range = self.held(range);
        if range.len() < 2 || self.chords {
            return false;
        }
        let (first, last) = (self.notes[range.start], self.notes[range.end - 1]);
        let centre = phosphor_dsp::retune::centre_between(contour, first.start, last.end).map_or(first.centre, settled_pitch);
        // A first note that was moved keeps sounding where it was moved
        // to; one that was not stays as sung.
        let cents = if first.cents == 0.0 { 0.0 } else { (first.pitch() - centre) * 100.0 };
        let joined = PitchNote { end: last.end, centre, ..first }.moved_to(cents);
        self.notes.splice(range, [joined]);
        true
    }

    /// Where note `index` is likeliest cut: the hop where its pitch, as
    /// `contour` heard it, jumps furthest, away from its ends — the frame
    /// a split starts at.
    #[must_use]
    pub fn likeliest_cut(&self, index: usize, contour: &Contour) -> Option<u64> {
        let note = self.notes.get(index)?;
        let least = (SHORTEST_S * contour.rate) as u64;
        let (from, to) = ((note.start + least) / contour.hop as u64, (note.end.saturating_sub(least)) / contour.hop as u64);
        if from >= to {
            return None;
        }
        let jump = |k: usize| {
            let (a, b) = (contour.hz.get(k.saturating_sub(4)).copied().unwrap_or(0.0), contour.hz.get(k + 4).copied().unwrap_or(0.0));
            if a > 0.0 && b > 0.0 { (f64::from(b) / f64::from(a)).log2().abs() } else { 0.0 }
        };
        let best = (from as usize..to as usize).max_by(|&a, &b| jump(a).total_cmp(&jump(b)))?;
        Some(if jump(best) > 0.0 { best as u64 * contour.hop as u64 } else { (note.start + note.end) / 2 })
    }

    /// The note a frame of the take is in, or the nearest after it.
    #[must_use]
    pub fn note_at(&self, frame: u64) -> Option<usize> {
        self.notes.iter().position(|n| frame < n.end)
    }
}

/// The drift a step on from `now`: kept, half, flat, and round again.
#[must_use]
pub fn next_drift(now: f64) -> f64 {
    if now > 0.5 {
        0.5
    } else if now > 0.0 {
        0.0
    } else {
        1.0
    }
}

/// A piece shorter than this, seconds, is not a note: a split that would
/// leave one is refused.
const SHORTEST_S: f64 = 0.04;
