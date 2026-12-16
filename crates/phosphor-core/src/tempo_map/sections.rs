//! The song's sections and its end, as the map keeps them.
//!
//! A section is a named boundary on a bar line; it runs to the next
//! boundary, or — the last one — to the song's end. The stretch before the
//! first boundary belongs to no section. The end is the player's own mark
//! when there is one; without it the song ends where its music does, which
//! only the app can work out (`phosphor_app::timeline::song_end`).
//!
//! Kept in the map so that every edit of the song's timeline — a tempo
//! change, a signature, a section moved with its content — is one value,
//! swapped whole. The audio thread holds the map but never reads these:
//! a jump to a section is worked out on the UI side and handed to the
//! transport as two ticks.

use std::sync::Arc;

use super::{tidy, TempoMap};

/// A section from `tick` on, called `name`. The name is shared, so a map
/// rebuilt around it never copies the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionPoint {
    pub tick: i64,
    pub name: Arc<str>,
}

impl TempoMap {
    /// This map with `sections` and `end` in place of its own. Tidied like
    /// the other points: sorted, one per tick, none before the song; an end
    /// at or before the top of the song is no end.
    #[must_use]
    pub fn with_sections(mut self, mut sections: Vec<SectionPoint>, end: Option<i64>) -> Self {
        tidy(&mut sections, |p| p.tick);
        self.sections = sections;
        self.end = end.filter(|&e| e > 0);
        self
    }

    /// A map of these tempos and signatures, keeping this one's sections
    /// and end — every edit of the tempo or signature rows goes through it,
    /// so none of them drops a section on the way.
    #[must_use]
    pub fn with_points(&self, tempos: Vec<super::TempoPoint>, meters: Vec<super::MeterPoint>) -> Self {
        Self::new(tempos, meters).with_sections(self.sections.clone(), self.end)
    }

    #[must_use]
    pub fn sections(&self) -> &[SectionPoint] {
        &self.sections
    }

    /// The song's end as the player marked it.
    #[must_use]
    pub fn end(&self) -> Option<i64> {
        self.end
    }

    /// The section a tick is in: the last boundary at or before it. `None`
    /// before the first one, and at or past the marked end.
    #[must_use]
    pub fn section_at(&self, tick: i64) -> Option<usize> {
        if self.end.is_some_and(|end| tick >= end) {
            return None;
        }
        self.sections.partition_point(|p| p.tick <= tick).checked_sub(1)
    }

    /// Where section `index` stops: the next boundary or the marked end,
    /// whichever comes first; `None` when there is neither — the last
    /// section runs to wherever the music stops.
    #[must_use]
    pub fn section_stop(&self, index: usize) -> Option<i64> {
        match (self.sections.get(index + 1).map(|p| p.tick), self.end) {
            (Some(next), Some(end)) => Some(next.min(end)),
            (next, end) => next.or(end),
        }
    }
}
