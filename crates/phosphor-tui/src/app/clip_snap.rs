//! App methods: where a clip's edge lands — on the grid, pulled onto an
//! edge near it by the magnet, or, with snap off, exactly where it is put.
//!
//! One answer for the mouse and the keys. A clip carried or an edge
//! dragged lands on the grid line nearest the pointer, unless one of its
//! edges comes within a column of another clip's edge, the playhead or the
//! loop brace's ends (see `phosphor_app::state::magnet`); the keys step on
//! the grid and stop once at those same places on their way. The grid is
//! the zoom's on auto, or the one `` ` `` chose (see
//! `phosphor_app::state::lane_grid`). `#` turns the grid and the magnet off
//! together: the mouse puts a clip on the very tick under the pointer, and
//! a key moves it one column, the smallest move there is to see — `z`
//! makes that finer.

use super::*;
use crate::state::magnet::Pull;
use crate::state::LoopStep;

impl App {
    /// `#` on the lanes, or Space `#`: snap on or off, kept with the song.
    /// A setting, as Ableton's snap switch is, so not an undo step — but
    /// the song no longer matches its file, and quitting asks.
    pub(crate) fn toggle_clip_snap(&mut self) {
        self.nav.clip_snap = !self.nav.clip_snap;
        self.song_setting_changed();
        self.flash(if self.nav.clip_snap {
            "snap on \u{b7} clips step on the grid and meet edges"
        } else {
            "snap off \u{b7} keys move a column \u{b7} z for finer \u{b7} # snaps"
        });
    }

    /// `#` in the piano roll: the roll's own snap on or off — the switch
    /// on its settings tab. On, moved notes land on the grid and a dragged
    /// note edge on the grid line nearest the pointer; off, notes keep
    /// their offsets as they move and an edge lands on the cell under the
    /// pointer, as fine as the zoom draws.
    pub(crate) fn toggle_roll_snap(&mut self) {
        let roll = &mut self.nav.clip_view.piano_roll;
        roll.snap_enabled = !roll.snap_enabled;
        let on = roll.snap_enabled;
        self.flash(if on {
            "snap on \u{b7} notes and edges land on the grid"
        } else {
            "snap off \u{b7} notes and edges go where placed"
        });
    }

    /// `` ` `` on the lanes: the next grid clips snap to, round auto, bar,
    /// 1/2, beat, 1/8, 1/16, 1/32 and the triplets.
    pub(crate) fn step_lane_grid(&mut self) {
        self.set_lane_grid(crate::state::lane_grid::next_grid(self.nav.lane_grid));
    }

    /// The lanes' grid set to `grid` (`None`, auto), kept with the song —
    /// a setting, as snap is, so not an undo step.
    pub(crate) fn set_lane_grid(&mut self, grid: Option<LoopStep>) {
        self.nav.lane_grid = grid;
        self.song_setting_changed();
        let words = crate::state::lane_grid::grid_words(grid);
        let how = match (grid, self.nav.clip_snap) {
            (_, false) => "snap is off \u{b7} # turns it on",
            (None, true) => "follows the zoom \u{b7} ` for the next",
            (Some(_), true) => "at every zoom \u{b7} ` for the next",
        };
        self.flash(format!("grid {words} \u{b7} {how}"));
    }

    /// One column of the lanes as last drawn, in ticks: as far as the
    /// magnet reaches, and what a key moves a clip with snap off. A
    /// sixteenth before the lanes are drawn.
    pub(crate) fn lane_cell(&self) -> i64 {
        self.lane_view()
            .map(|(ruler, view)| view.ticks() / i64::from(ruler.width.max(1)))
            .unwrap_or(Transport::PPQ / 4)
            .max(1)
    }

    /// How far one key moves a clip, or an edge, from `at`: a step of the
    /// zoom's grid — or one column with snap off.
    pub(crate) fn clip_step_at(&self, at: i64) -> i64 {
        if !self.nav.clip_snap {
            return self.lane_cell();
        }
        let (grid, map) = (self.clip_grid(), &self.nav.tempo);
        grid.after(map, at) - grid.before(map, grid.after(map, at))
    }

    /// The next place a key takes a clip's edge from `at`, `dir` -1 or 1:
    /// the grid line beyond, or a column on with snap off.
    pub(crate) fn key_place(&self, at: i64, dir: i64) -> i64 {
        if !self.nav.clip_snap {
            return at + dir.signum() * self.lane_cell();
        }
        let (grid, map): (LoopStep, _) = (self.clip_grid(), &self.nav.tempo);
        if dir > 0 { grid.after(map, at) } else { grid.before(map, at) }
    }

    /// Where a clip lands when the pointer would put its edges at `raw`
    /// plus each of `offsets` (`[0, length]` for a clip carried whole,
    /// `[0]` for one edge dragged) on track `lane`, the clips at `moving`
    /// going with it: on the edge the magnet pulls it onto, or else on the
    /// grid line nearest — or, snap off, at `raw`. The pull is in the
    /// answer when it took the clip off the grid, which is when the bar
    /// has something to say about it.
    pub(crate) fn snap_place(&self, raw: i64, offsets: &[i64], lane: usize, moving: &[(usize, usize)]) -> (i64, Option<Pull>) {
        let grid = self.grid_place(raw);
        if !self.nav.clip_snap {
            return (raw, None);
        }
        let playhead = self.engine.transport.position_ticks();
        // Only what the player can see pulls, as in Logic: the rows on
        // screen and the stretch of song the lanes show — a clip scrolled
        // away never takes a drop it gives no sight of.
        let mut magnet = self.nav.magnet(lane, &self.nav.shown_rows(), moving, playhead);
        if let Some((_, view)) = self.lane_view() {
            magnet.edges.retain(|&(edge, _)| (view.first_tick()..=view.end_tick()).contains(&edge));
        }
        match magnet.pull(raw, offsets, self.lane_cell()) {
            Some((at, pull)) => (at, (at != grid).then_some(pull)),
            None => (grid, None),
        }
    }

    /// `tick` on the grid line nearest — or, snap off, `tick` itself: where
    /// a paste lands, at the playhead (`p` on a name) or at the place
    /// right-clicked (paste here). No magnet: the place is the one asked
    /// for, the playhead itself or a spot chosen by the pointer.
    pub(crate) fn grid_place(&self, tick: i64) -> i64 {
        if self.nav.clip_snap {
            phosphor_app::state::razor::snap(self.clip_grid(), &self.nav.tempo, tick)
        } else {
            tick
        }
    }

    /// The places a key stops once on the way from `at` towards `to` —
    /// the playhead and the brace's ends, for a clip's edge at `at` plus
    /// each of `offsets` — with what the bottom bar says of each. None with
    /// snap off. The neighbours on its lane are `clip_ride`'s own stops.
    pub(crate) fn key_stops(&self, offsets: &[i64]) -> Vec<(i64, Pull)> {
        if !self.nav.clip_snap {
            return Vec::new();
        }
        let edges = self.nav.song_edges(self.engine.transport.position_ticks());
        edges.into_iter().flat_map(|(edge, pull)| offsets.iter().map(move |&o| (edge - o, pull))).collect()
    }
}

/// What a pull adds to the bottom bar's words: " · meets clip 2".
pub(crate) fn pull_words(pull: Option<Pull>) -> String {
    pull.map_or(String::new(), |p| format!(" \u{b7} {}", p.words()))
}
