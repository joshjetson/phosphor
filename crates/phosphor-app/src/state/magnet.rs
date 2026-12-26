//! The magnet: a clip's edge pulled onto another edge near it.
//!
//! A clip dragged, or moved and stretched by its keys, lands on the grid —
//! unless one of its edges comes within a column of something worth lining
//! up with: another clip's start or end, the playhead, either end of the
//! loop brace. Then it is pulled onto that instead, as Ableton, Bitwig and
//! Reaper pull a dragged item onto its neighbours, and the bottom bar says
//! what it met. Only that near: further off, the grid has it, so the magnet
//! never fights a hand that means to put a clip somewhere else.
//!
//! Only what is on screen pulls a drag — the front end keeps the edges to
//! the rows and the stretch of song the lanes show.
//!
//! The pull is measured in columns of the lanes as drawn, so it is the same
//! distance on screen at every zoom. Nearest wins; between two as near, a
//! clip on the lane it lands on comes first — butting clips together is
//! the commonest reason to want a magnet — then the brace, the playhead,
//! and clips on other tracks.
//!
//! The snap switch (`#`, saved with the song) turns the grid and the magnet
//! off together: then a clip goes exactly where it is put.
//!
//! Everything here is a function of the clips, the brace and a playhead
//! the caller reads; the front end owns the columns and the words' place.

use super::NavState;

/// What an edge was pulled onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    /// Another clip's start or end, by the number it shows; `same_lane`
    /// when it is on the track the moving clip lands on.
    Clip { number: usize, same_lane: bool },
    LoopStart,
    LoopEnd,
    Playhead,
}

impl Pull {
    /// The order two pulls just as near are taken in: lower first.
    fn rank(self) -> u8 {
        match self {
            Self::Clip { same_lane: true, .. } => 0,
            Self::LoopStart | Self::LoopEnd => 1,
            Self::Playhead => 2,
            Self::Clip { same_lane: false, .. } => 3,
        }
    }

    /// What the bottom bar says of it: "meets clip 2", "on the playhead".
    #[must_use]
    pub fn words(self) -> String {
        match self {
            Self::Clip { number, .. } => format!("meets clip {number}"),
            Self::LoopStart => "on the loop start".into(),
            Self::LoopEnd => "on the loop end".into(),
            Self::Playhead => "on the playhead".into(),
        }
    }
}

/// The edges a moving clip can be pulled onto, with what each one is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Magnet {
    pub edges: Vec<(i64, Pull)>,
}

impl Magnet {
    /// Where a clip whose edges sit at `at` plus each of `offsets` — `[0,
    /// length]` for a clip carried whole, `[0]` for the one edge dragged —
    /// is pulled to, and onto what: the nearest edge within `reach` ticks
    /// of any of them. `None` when nothing is that near.
    #[must_use]
    pub fn pull(&self, at: i64, offsets: &[i64], reach: i64) -> Option<(i64, Pull)> {
        let mut best: Option<(i64, u8, i64, Pull)> = None;
        for &offset in offsets {
            for &(edge, pull) in &self.edges {
                let shift = edge - (at + offset);
                if shift.abs() > reach {
                    continue;
                }
                let key = (shift.abs(), pull.rank());
                if best.is_none_or(|(d, r, ..)| key < (d, r)) {
                    best = Some((key.0, key.1, at + shift, pull));
                }
            }
        }
        best.map(|(.., to, pull)| (to, pull))
    }
}

impl NavState {
    /// The magnet for a clip landing on track `lane`: the starts and ends
    /// of the clips on `tracks` — the tracks shown — but those at `moving`,
    /// which go with it; the loop brace's ends while it shows; and
    /// `playhead`.
    ///
    /// A walk over the clips shown, once each time the pointer moves a
    /// clip — never on the audio thread, and a few hundred edges at most.
    #[must_use]
    pub fn magnet(&self, lane: usize, tracks: &[usize], moving: &[(usize, usize)], playhead: i64) -> Magnet {
        let mut edges = self.song_edges(playhead);
        for &t in tracks {
            let Some(track) = self.tracks.get(t) else { continue };
            for (c, clip) in track.clips.iter().enumerate() {
                if moving.contains(&(t, c)) {
                    continue;
                }
                let pull = Pull::Clip { number: clip.number, same_lane: t == lane };
                edges.push((clip.start_tick, pull));
                edges.push((clip.end_tick(), pull));
            }
        }
        Magnet { edges }
    }

    /// The edges that are no clip's: the loop brace's ends while it shows,
    /// and `playhead` — where the keys stop once on their way, as they stop
    /// at a neighbour.
    #[must_use]
    pub fn song_edges(&self, playhead: i64) -> Vec<(i64, Pull)> {
        let mut edges = Vec::with_capacity(3);
        if self.loop_editor.active || self.loop_editor.enabled {
            edges.push((self.loop_editor.start, Pull::LoopStart));
            edges.push((self.loop_editor.end, Pull::LoopEnd));
        }
        edges.push((playhead, Pull::Playhead));
        edges
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn magnet() -> Magnet {
        Magnet {
            edges: vec![
                (960, Pull::Clip { number: 2, same_lane: true }),
                (1000, Pull::Playhead),
                (1920, Pull::LoopStart),
                (1925, Pull::Clip { number: 5, same_lane: false }),
            ],
        }
    }

    #[test]
    fn an_edge_within_reach_is_pulled_and_one_beyond_is_not() {
        let m = magnet();
        assert_eq!(m.pull(950, &[0], 10), Some((960, Pull::Clip { number: 2, same_lane: true })));
        assert_eq!(m.pull(949, &[0], 10), None, "eleven ticks off is past a ten-tick reach");
        // The end edge counts as much as the start.
        assert_eq!(m.pull(500, &[0, 455], 10), Some((505, Pull::Clip { number: 2, same_lane: true })));
    }

    #[test]
    fn the_nearest_wins_and_then_the_lane_the_clip_lands_on() {
        let m = magnet();
        assert_eq!(m.pull(995, &[0], 50), Some((1000, Pull::Playhead)), "the playhead is nearer");
        let tie = Magnet { edges: vec![(100, Pull::Playhead), (100, Pull::Clip { number: 1, same_lane: true })] };
        assert_eq!(tie.pull(90, &[0], 20), Some((100, Pull::Clip { number: 1, same_lane: true })));
        let other = Magnet { edges: vec![(100, Pull::Clip { number: 1, same_lane: false }), (100, Pull::LoopEnd)] };
        assert_eq!(other.pull(110, &[0], 20), Some((100, Pull::LoopEnd)));
    }

    #[test]
    fn the_words_fit_the_bar() {
        assert_eq!(Pull::Clip { number: 12, same_lane: false }.words(), "meets clip 12");
        assert_eq!(Pull::LoopEnd.words(), "on the loop end");
    }
}
