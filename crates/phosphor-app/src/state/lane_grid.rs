//! The grid clips snap to on the lanes: auto, or a note value chosen.
//!
//! Auto is the rule the lanes always had — the finest of bar, beat, 1/8,
//! 1/16 and 1/32 still a column wide, so zooming in makes it finer (see
//! [`super::razor::razor_step`]). A chosen grid stays put at every zoom,
//! and may be a half note or a triplet, which auto never is: a drag, the
//! keys that move and stretch a clip, the razor and the magnet's fallback
//! all land on it. Steps count from each bar line on the song's own tempo
//! map, as the brace's do, so a triplet grid starts again on every bar of
//! a song that changes meter.
//!
//! The setting is the song's: saved with it, auto when the song says
//! nothing — every song written before there was a choice.

use super::LoopStep;

/// Every grid the lanes can be set to, in the order `` ` `` walks them and
/// the menu lists them: `None` is auto.
pub const LANE_GRIDS: [Option<LoopStep>; 10] = [
    None,
    Some(LoopStep::Bar),
    Some(LoopStep::Half),
    Some(LoopStep::Beat),
    Some(LoopStep::Eighth),
    Some(LoopStep::Sixteenth),
    Some(LoopStep::ThirtySecond),
    Some(LoopStep::QuarterT),
    Some(LoopStep::EighthT),
    Some(LoopStep::SixteenthT),
];

/// What the screen calls a lanes' grid: "auto", "1/8T".
#[must_use]
pub fn grid_words(grid: Option<LoopStep>) -> &'static str {
    grid.map_or("auto", LoopStep::label)
}

/// The grid after `grid`, round the list.
#[must_use]
pub fn next_grid(grid: Option<LoopStep>) -> Option<LoopStep> {
    let at = LANE_GRIDS.iter().position(|&g| g == grid).unwrap_or(0);
    LANE_GRIDS[(at + 1) % LANE_GRIDS.len()]
}

/// The grid a song names by its words — `None` (auto) for anything else,
/// so a song from a newer build with a grid this one lacks still opens.
#[must_use]
pub fn grid_named(words: &str) -> Option<LoopStep> {
    LANE_GRIDS.iter().flatten().copied().find(|g| g.label() == words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::razor::snap;
    use phosphor_core::tempo_map::TempoMap;

    #[test]
    fn the_list_walks_round_and_every_grid_reads_back_by_its_name() {
        let mut grid = None;
        for _ in 0..LANE_GRIDS.len() {
            grid = next_grid(grid);
            assert_eq!(grid_named(grid_words(grid)), grid);
        }
        assert_eq!(grid, None, "ten steps come back to auto");
        assert_eq!(grid_named("1/64"), None);
    }

    /// The piano roll's grid and the lanes' agree on every note value they
    /// share, in ticks and in words.
    #[test]
    fn the_piano_rolls_grid_and_the_lanes_agree() {
        use crate::state::GridResolution as G;
        use phosphor_core::transport::Transport;
        let map = TempoMap::default();
        let pairs = [
            (G::Eighth, LoopStep::Eighth),
            (G::Sixteenth, LoopStep::Sixteenth),
            (G::ThirtySecond, LoopStep::ThirtySecond),
            (G::QuarterT, LoopStep::QuarterT),
            (G::EighthT, LoopStep::EighthT),
            (G::SixteenthT, LoopStep::SixteenthT),
        ];
        for (roll, lanes) in pairs {
            assert_eq!(Some(roll.step_ticks(Transport::PPQ)), lanes.step_at(&map, 0), "{roll:?}");
            assert_eq!(roll.label(), lanes.label());
        }
    }

    #[test]
    fn triplets_land_on_exact_ticks() {
        let map = TempoMap::default();
        assert_eq!(snap(LoopStep::EighthT, &map, 330), 320);
        assert_eq!(snap(LoopStep::QuarterT, &map, 1300), 1280);
        assert_eq!(snap(LoopStep::SixteenthT, &map, 3839), 3840);
        assert_eq!(LoopStep::EighthT.after(&map, 3840 - 1), 3840);
    }
}
