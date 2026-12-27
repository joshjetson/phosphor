//! The song's bars across the clip the roll shows: which bar a column is
//! in, where a bar starts, and the range the clip covers.
//!
//! The roll counts bars as the transport, the lanes and the sections do —
//! the song's own, from the tempo map — so "bar 17" means the same bar
//! wherever it is read. A looped clip's roll is one time round, numbered
//! as the first.

use phosphor_core::tempo_map::TempoMap;

use crate::state::{Clip, NavState};

/// The bars over a clip of `len` ticks from `start`, split into `columns`
/// roll columns.
#[derive(Debug, Clone, Copy)]
pub struct ClipBars<'a> {
    map: &'a TempoMap,
    start: i64,
    len: i64,
    columns: usize,
}

impl<'a> ClipBars<'a> {
    #[must_use]
    pub fn new(map: &'a TempoMap, start: i64, len: i64, columns: usize) -> Self {
        Self { map, start, len: len.max(1), columns: columns.max(1) }
    }

    /// The song tick column `col` starts on.
    #[must_use]
    pub fn tick_of(&self, col: usize) -> i64 {
        self.start + (col as i128 * self.len as i128 / self.columns as i128) as i64
    }

    /// The column a song tick falls in, kept inside the clip.
    #[must_use]
    pub fn column_of(&self, tick: i64) -> usize {
        let into = (tick - self.start).clamp(0, self.len - 1);
        (into as i128 * self.columns as i128 / self.len as i128) as usize
    }

    /// The song bar, from one, that column `col` is in.
    #[must_use]
    pub fn bar_of(&self, col: usize) -> i64 {
        self.map.bar_at(self.tick_of(col)) + 1
    }

    /// The first and last song bars the clip covers, from one.
    #[must_use]
    pub fn range(&self) -> (i64, i64) {
        (self.map.bar_at(self.start) + 1, self.map.bar_at(self.start + self.len - 1) + 1)
    }

    /// The column song bar `bar` (from one) starts in — the clip's first
    /// column for the bar it starts partway through.
    #[must_use]
    pub fn column_of_bar(&self, bar: i64) -> usize {
        self.column_of(self.map.bar_start(bar - 1))
    }

    /// How many columns the bar the clip starts in holds: the bar zoom
    /// levels are counted in it.
    #[must_use]
    pub fn bar_columns(&self) -> f64 {
        let bar = self.map.bar_at(self.start);
        let ticks = self.map.bar_start(bar + 1) - self.map.bar_start(bar);
        ticks as f64 * self.columns as f64 / self.len as f64
    }
}

impl NavState {
    /// The bars over the clip the roll shows, laid on its columns.
    #[must_use]
    pub fn roll_bars(&self) -> Option<ClipBars<'_>> {
        let clip: &Clip = self.active_clip()?;
        Some(ClipBars::new(&self.tempo, clip.start_tick, clip.content_ticks(), self.clip_view.piano_roll.column_count))
    }

    /// Which bars the roll's window shows, of which the clip covers:
    /// "bars 9-16 of 64" for a clip from the top of the song, "bars 25-32
    /// in 17-80" for one further on.
    #[must_use]
    pub fn roll_view_words(&self) -> Option<String> {
        let (from, to, first, last) = self.roll_view_bars()?;
        let shown = if from == to { format!("bar {from}") } else { format!("bars {from}-{to}") };
        Some(if first == 1 { format!("{shown} of {last}") } else { format!("{shown} in {first}-{last}") })
    }

    /// The bars the roll's window starts and ends in, and the clip's first
    /// and last bars: the numbers behind [`Self::roll_view_words`], for a
    /// line too narrow for the words.
    #[must_use]
    pub fn roll_view_bars(&self) -> Option<(i64, i64, i64, i64)> {
        let bars = self.roll_bars()?;
        let pr = &self.clip_view.piano_roll;
        let last_col = (pr.scroll_x + pr.visible_columns.max(1) - 1).min(pr.column_count.max(1) - 1);
        let (first, last) = bars.range();
        Some((bars.bar_of(pr.scroll_x), bars.bar_of(last_col), first, last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

    #[test]
    fn a_clip_from_bar_17_counts_the_songs_bars() {
        let map = TempoMap::default();
        let bars = ClipBars::new(&map, 16 * BAR, 64 * BAR, 512);
        assert_eq!(bars.range(), (17, 80));
        assert_eq!(bars.bar_of(0), 17);
        assert_eq!(bars.bar_of(8), 18);
        assert_eq!(bars.column_of_bar(25), 64);
        assert_eq!(bars.column_of_bar(1), 0, "before the clip is its start");
        assert!((bars.bar_columns() - 8.0).abs() < 1e-9);
    }
}
