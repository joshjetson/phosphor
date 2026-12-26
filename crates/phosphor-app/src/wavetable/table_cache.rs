//! The table the editor is on, kept worked out a frame at a time.
//!
//! Building a whole table — a forward FFT a frame, then an inverse one for
//! the cycle and each of nine levels — took 41 ms for 256 frames on the
//! owner's Mac, and several times that on a Raspberry Pi: too much to pay
//! on every key of a ride or every step of a drag. The editor keeps the
//! table here instead: the points as drawn and every frame worked out but
//! not yet levelled (`phosphor_dsp`'s `build::Frame`). An edit works out
//! again only the frames it changed — about 0.2 ms each — and assembles the
//! table, which is a multiply and a copy a point (and writing its file,
//! another copy): a few milliseconds for a full table, nothing for a small
//! one. The assembled table is the very one its file builds, to the bit, so
//! a song saved and opened again plays what was heard.
//!
//! The cache names the track, oscillator and table it holds; anything else
//! on the oscillator — an undo, a turned knob, an import — and it is worked
//! out afresh, once, the cost of one whole build.

use phosphor_dsp::wavetable::table::build::{assemble, Builder, Frame};
use phosphor_plugin::wavetable::FRAME;

use super::table_edit::Editing;
use super::user::{self, UserTable};

pub struct TableCache {
    track: usize,
    osc: usize,
    /// The id of the table it holds.
    id: u64,
    name: String,
    smooth: bool,
    points: Vec<f32>,
    frames: Vec<Frame>,
    builder: Builder,
}

impl std::fmt::Debug for TableCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableCache").field("track", &self.track).field("osc", &self.osc).field("frames", &self.frames.len()).finish()
    }
}

impl TableCache {
    /// Oscillator `osc`'s table on `track` as `here` shows it, every frame
    /// worked out: the cost of one whole build.
    #[must_use]
    pub fn new(track: usize, osc: usize, here: &Editing) -> Self {
        let mut builder = Builder::new();
        let points = here.points().to_vec();
        let frames = points.as_chunks::<FRAME>().0.iter().map(|cycle| work_out(&mut builder, cycle)).collect();
        let table = &here.table;
        Self { track, osc, id: table.id(), name: table.name().to_string(), smooth: table.smooth(), points, frames, builder }
    }

    /// Whether this is the table oscillator `osc` on `track` plays now.
    #[must_use]
    pub fn holds(&self, track: usize, osc: usize, id: u64) -> bool {
        (self.track, self.osc, self.id) == (track, osc, id)
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.frames.len()
    }

    /// Frame `i`'s points as drawn.
    #[must_use]
    pub fn frame(&self, i: usize) -> &[f32] {
        &self.points[i * FRAME..(i + 1) * FRAME]
    }

    /// Frame `i`'s points changed by `change`, and that frame alone worked
    /// out again.
    pub fn edit(&mut self, i: usize, change: impl FnOnce(&mut [f32])) {
        change(&mut self.points[i * FRAME..(i + 1) * FRAME]);
        self.frames[i] = work_out(&mut self.builder, &self.points[i * FRAME..(i + 1) * FRAME]);
    }

    /// A copy of frame `i` after it: nothing to work out.
    pub fn insert_copy(&mut self, i: usize) {
        let at = (i + 1) * FRAME;
        let copy = self.frame(i).to_vec();
        self.points.splice(at..at, copy);
        self.frames.insert(i + 1, self.frames[i].clone());
    }

    /// Frame `i` taken away.
    pub fn remove(&mut self, i: usize) {
        self.points.drain(i * FRAME..(i + 1) * FRAME);
        self.frames.remove(i);
    }

    /// Frames `a` and `b` (`a < b`) change places.
    pub fn swap(&mut self, a: usize, b: usize) {
        let (head, tail) = self.points.split_at_mut(b * FRAME);
        head[a * FRAME..(a + 1) * FRAME].swap_with_slice(&mut tail[..FRAME]);
        self.frames.swap(a, b);
    }

    /// The table as it stands, as a user table remembering factory place
    /// `place`; the cache names it from now on.
    pub fn table(&mut self, place: usize) -> UserTable {
        let table = assemble(&self.name, &self.frames, self.smooth);
        self.id = table.id();
        user::built(&self.name, self.points.clone(), self.smooth, table, place)
    }
}

/// One cycle of points worked out, as a whole build from its file works it
/// out.
fn work_out(builder: &mut Builder, cycle: &[f32]) -> Frame {
    let cycle: Vec<f64> = cycle.iter().map(|&p| f64::from(p)).collect();
    builder.frame_of_cycle(&cycle)
}
