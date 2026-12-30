//! Quantize: notes pulled toward a grid — some of the way, swung, their
//! ends too if asked — always from where they were played.
//!
//! Each note keeps where it was played ([`NoteSnapshot::played`]), so a
//! second quantize at a softer strength works from the performance, not
//! from the first quantize, and a strength of nothing gives the take back.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::groove::Warp;

use super::{drop_doubles, follow, MIN_LEN};

/// The grids quantize offers, coarse to fine, then the triplets: a word
/// and its step in ticks at 960 to the quarter.
pub const GRIDS: [(&str, i64); 8] = [
    ("1/2", 1920),
    ("1/4", 960),
    ("1/8", 480),
    ("1/16", 240),
    ("1/32", 120),
    ("1/4T", 640),
    ("1/8T", 320),
    ("1/16T", 160),
];

/// How a quantize goes: the grid (an index into [`GRIDS`]), how far of
/// the way each note moves, the swing of the grid's second lines and
/// whether the ends snap too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quantize {
    pub grid: usize,
    /// 0 (the played timing back) to 100 (on the grid).
    pub strength: u8,
    /// 50 (straight) to 75; a triplet grid plays it straight.
    pub swing: u8,
    pub ends: bool,
}

impl Quantize {
    /// The settings a first quantize opens on: the grid, all the way,
    /// straight, the lengths as played.
    #[must_use]
    pub fn on(grid: usize) -> Self {
        Self { grid: grid.min(GRIDS.len() - 1), strength: 100, swing: phosphor_core::groove::MIN_SWING, ends: false }
    }

    /// All the way to the roll's grid `grid`, straight: what a record
    /// quantize does to a take.
    #[must_use]
    pub fn of_grid(grid: crate::state::GridResolution) -> Self {
        let step = grid.step_ticks(phosphor_core::transport::Transport::PPQ);
        Self::on(GRIDS.iter().position(|(_, t)| *t == step).unwrap_or(3))
    }

    /// The grid's word.
    #[must_use]
    pub fn grid_word(&self) -> &'static str {
        GRIDS[self.grid.min(GRIDS.len() - 1)].0
    }

    /// Whether the grid is a triplet one, which a swing means nothing on.
    #[must_use]
    pub fn triplet(&self) -> bool {
        self.grid_word().ends_with('T')
    }

    fn warp(&self) -> Warp {
        let swing = if self.triplet() { phosphor_core::groove::MIN_SWING } else { self.swing };
        Warp::swing(swing, GRIDS[self.grid.min(GRIDS.len() - 1)].1)
    }
}

/// `from` moved `strength` percent of the way to `to`, to the nearest tick.
fn toward(from: i64, to: i64, strength: u8) -> i64 {
    from + ((to - from) * i64::from(strength.min(100)) * 2 + 100).div_euclid(200)
}

/// Quantize the notes at `picked` of a clip whose content is `len` ticks
/// long. Returns how many moved and the quantized notes' new places: two
/// strikes of one key pulled onto one tick are one note, the harder.
pub fn quantize(notes: &mut Vec<NoteSnapshot>, picked: &[usize], q: Quantize, len: i64) -> (usize, Vec<usize>) {
    let warp = q.warp();
    let mut moved = 0;
    for &i in picked {
        let Some(n) = notes.get_mut(i) else { continue };
        let (played_start, played_end) = (n.played_start(), n.played_end());
        let start = toward(played_start, warp.nearest_line(played_start), q.strength);
        let end = if q.ends {
            let aim = warp.nearest_line(played_end).max(warp.nearest_line(played_start) + MIN_LEN);
            toward(played_end, aim, q.strength).max(start + MIN_LEN.min(played_end - played_start))
        } else {
            start + (played_end - played_start)
        };
        let duration = (end - start).clamp(1, len.max(1));
        // Inside the clip, or a note snapped to its end would vanish from
        // the roll while still playing.
        let start = start.clamp(0, (len - duration).max(0));
        if (start, duration) != (n.start_tick, n.duration_ticks) {
            moved += 1;
        }
        n.place_keeping_played(start, duration);
    }
    let map = drop_doubles(notes);
    (moved, follow(picked, &map))
}
