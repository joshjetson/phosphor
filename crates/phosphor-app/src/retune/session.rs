//! How a take's notes go into a `.phos` file and come back.
//!
//! Each note is its frames, the pitch it was sung round and what the player
//! did to it — every field at its default left out — so a clip with no
//! pitch edits writes nothing new, and a song from before the take editor
//! opens with none. The render is never written: it is made again from the
//! take and these.

use serde::{Deserialize, Serialize};

use super::{PitchNote, TakeNotes};

/// One note as the file stores it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionNote {
    pub start: u64,
    pub end: u64,
    pub centre: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cents: f64,
    #[serde(default = "as_sung", skip_serializing_if = "is_as_sung")]
    pub drift: f64,
    #[serde(default = "kept", skip_serializing_if = "is_kept")]
    pub formant: bool,
}

/// One take's notes as the file stores them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionTakeNotes {
    /// The take's place in its clip's stack. Absent when the first.
    #[serde(default, skip_serializing_if = "is_first")]
    pub take: usize,
    /// A take of chords, moved whole. Absent when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chords: bool,
    pub notes: Vec<SessionNote>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn as_sung() -> f64 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_as_sung(v: &f64) -> bool {
    *v == 1.0
}

fn kept() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_kept(v: &bool) -> bool {
    *v
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_first(v: &usize) -> bool {
    *v == 0
}

impl SessionTakeNotes {
    #[must_use]
    pub fn from_notes(notes: &TakeNotes) -> Self {
        Self {
            take: notes.take,
            chords: notes.chords,
            notes: notes
                .notes
                .iter()
                .map(|n| SessionNote { start: n.start, end: n.end, centre: n.centre, cents: n.cents, drift: n.drift, formant: n.formant })
                .collect(),
        }
    }

    /// The notes back, every number held to what a note can be — a file
    /// edited by hand never makes a note the editor could not.
    #[must_use]
    pub fn to_notes(&self) -> TakeNotes {
        let finite = |v: f64, or: f64| if v.is_finite() { v } else { or };
        let notes = self
            .notes
            .iter()
            .filter(|n| n.end > n.start)
            .map(|n| {
                let note = PitchNote::found(n.start, n.end, finite(n.centre, 60.0).clamp(0.0, 127.0));
                PitchNote { drift: finite(n.drift, 1.0).clamp(0.0, 1.0), formant: n.formant, ..note }.moved_to(finite(n.cents, 0.0))
            })
            .collect();
        TakeNotes { take: self.take, chords: self.chords, notes }
    }
}
