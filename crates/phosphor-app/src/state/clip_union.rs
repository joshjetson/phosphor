//! Several clips of notes made one: the music each holds, laid into the
//! coordinates of the clip that takes their place.
//!
//! Three things on the lanes make one clip of several — a take that lands
//! over clips, a section pasted over clips, and the join (`g`) — and each
//! must sound as the clips did. One road for all three: a clip's notes go
//! in as it played them, its groove written in, unless every clip shares
//! the groove the new one will play, when they go in as drawn; its hidden
//! notes and its controllers go in too, shifted to the new clip's start.
//! A looped clip is laid out (`Clip::unroll`) by the caller first, since
//! only the caller knows whether its loop folds into the new clip instead.

use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::tempo_map::TempoMap;

use super::Clip;

/// The music of the clips absorbed so far, in ticks from the new clip's
/// start.
#[derive(Debug, Default)]
pub struct Union {
    pub notes: Vec<NoteSnapshot>,
    pub hidden: Vec<NoteSnapshot>,
    pub controls: Vec<ClipEvent>,
}

impl Union {
    /// Take in clip `c`'s music, the new clip starting at `start`. With
    /// `grooved`, the new clip plays the groove `c` plays, so its notes go
    /// in as drawn; otherwise as they were heard.
    pub fn absorb(&mut self, c: &Clip, start: i64, map: &TempoMap, grooved: bool) {
        let shift = c.start_tick - start;
        let notes = if grooved { std::borrow::Cow::Borrowed(c.notes.as_slice()) } else { c.heard_notes(map) };
        self.notes.extend(notes.iter().map(|n| NoteSnapshot { start_tick: n.start_tick + shift, ..n.clone() }));
        self.hidden.extend(c.hidden_notes.iter().map(|n| NoteSnapshot { start_tick: n.start_tick + shift, ..n.clone() }));
        self.controls.extend(c.controls.iter().map(|e| ClipEvent { tick: e.tick + shift, ..*e }));
    }

    /// The groove every one of `clips` plays, when they all play the same
    /// one — which the clip made of them then plays, their notes as drawn.
    /// `None` when any plays another, or none: the new clip plays straight.
    #[must_use]
    pub fn shared_groove<'a>(mut clips: impl Iterator<Item = &'a Clip>) -> Option<phosphor_core::groove::Groove> {
        let first = clips.next()?.playing_groove()?;
        clips.all(|c| c.playing_groove() == Some(first)).then_some(first)
    }

    /// The clip these make, `length` long from `start`: not looped, not
    /// linked, not a pattern — its own music, playing `groove`.
    #[must_use]
    pub fn into_clip(self, start: i64, length: i64, groove: Option<phosphor_core::groove::Groove>) -> Clip {
        Clip {
            hidden_notes: self.hidden,
            controls: self.controls,
            groove,
            has_content: true,
            ..Clip::of_notes(start, length, self.notes)
        }
    }
}
