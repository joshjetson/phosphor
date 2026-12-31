//! The plan, cutting a render of notes where they were played — see
//! [`super::super::played`].

use super::super::markers::{ms_to_frames, Marker};
use super::super::onset::PRE_ROLL_MS;
use super::super::played::{self, Played, SameChord};
use super::{ChopMode, ChopPlan};

impl ChopPlan {
    /// The recording is a render of notes, which began as `played` says:
    /// [`ChopMode::AsPlayed`] is offered, and opened on.
    pub fn set_played(&mut self, played: Vec<Played>) {
        self.played = Some(played);
        self.mode = ChopMode::AsPlayed;
        self.redetect();
    }

    /// The modes this recording offers, in the order the mode row walks.
    #[must_use]
    pub fn modes(&self) -> Vec<ChopMode> {
        let mut modes = ChopMode::ALL.to_vec();
        if self.played.is_some() {
            modes.insert(0, ChopMode::AsPlayed);
        }
        modes
    }

    /// A cut just ahead of every chord played, as a detected hit's is.
    pub(super) fn played_cuts(&self) -> Vec<Marker> {
        let lead = ms_to_frames(PRE_ROLL_MS, self.pcm.sample_rate);
        let (start, _) = self.region;
        self.played
            .iter()
            .flatten()
            .map(|p| {
                let strength = 20.0 * (f32::from(p.velocity.max(1)) / 127.0).log10();
                let cut = Marker::at(&self.pcm, p.frame.saturating_sub(lead).max(start), strength, false);
                Marker { frame: cut.frame.max(start), ..cut }
            })
            .collect()
    }

    /// The chord a cut marks, as played: the first starting at or after
    /// it, if within a pre-roll and a snap. `None` for a cut of the
    /// player's own, or in any other mode. The chords are in order, so it
    /// is a binary search: the card asks this of every cut, every frame.
    fn chord_at(&self, frame: u64) -> Option<&Played> {
        if self.mode != ChopMode::AsPlayed {
            return None;
        }
        let reach = ms_to_frames(PRE_ROLL_MS + 1.0, self.pcm.sample_rate);
        let chords = self.played.as_deref()?;
        chords.get(chords.partition_point(|p| p.frame < frame)).filter(|p| p.frame - frame <= reach)
    }

    /// The key each slice plays from, counting from [`Self::first`]: one
    /// each, or — as played, a chord again sharing its key — fewer.
    #[must_use]
    pub fn slice_keys(&self) -> Vec<usize> {
        let chords: Vec<Option<&Played>> = self.cuts().iter().map(|m| self.chord_at(m.frame)).collect();
        let same = if self.mode == ChopMode::AsPlayed { self.same } else { SameChord::EachOwn };
        played::keys(&chords, same)
    }

    /// How many keys the chop lands on.
    #[must_use]
    pub fn key_count(&self) -> usize {
        self.slice_keys().iter().copied().max().map_or(0, |k| k + 1)
    }
}
