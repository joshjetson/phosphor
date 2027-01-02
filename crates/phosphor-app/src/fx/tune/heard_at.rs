//! Where in the song the sound Tune puts out was sung.
//!
//! The corrected sound is `late` frames behind what comes in, so the chord
//! that matters for a frame is the one `late` frames before the block's
//! own tick. Across a seam in song time — a loop going round, a section
//! jump, the playhead moved — that earlier sound was sung before the seam,
//! on the other side of it: just after a loop wraps, the last few
//! milliseconds of the loop's end, not the bar before the loop's start
//! (or nothing, at bar 1). So the last seam is kept, and a tick that falls
//! before it is read on the far side.

use phosphor_core::fx::FxContext;

/// A seam this many ticks or less is the clock's own rounding, not a jump.
const ROUNDING: i64 = 2;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct HeardAt {
    /// The tick the last block ended on, as it was played, while playing.
    ran_to: Option<i64>,
    /// The last seam: song time began again at `.0`, having reached `.1`.
    seam: Option<(i64, i64)>,
}

impl HeardAt {
    /// A block about to play: remember a seam where it does not follow on
    /// from the last. Then, once played, [`Self::ran`].
    pub fn begin(&mut self, ctx: &FxContext<'_>) {
        if !ctx.playing || ctx.ticks_per_sample <= 0.0 {
            *self = Self::default();
            return;
        }
        if let Some(to) = self.ran_to.filter(|&to| (ctx.tick - to).abs() > ROUNDING) {
            self.seam = Some((ctx.tick, to));
        }
    }

    /// The block of `frames` has played.
    pub fn ran(&mut self, ctx: &FxContext<'_>, frames: usize) {
        self.ran_to = (ctx.playing && ctx.ticks_per_sample > 0.0).then(|| ctx.tick + (frames as f64 * ctx.ticks_per_sample).round() as i64);
    }

    /// The song tick the sound at frame `frame` of the block was heard at,
    /// and the frame, past `frame`, where that reading stops holding: the
    /// seam, while the sound is from before it. Stopped, the playhead.
    pub fn tick_at(&mut self, ctx: &FxContext<'_>, frame: usize, late: usize) -> (i64, Option<usize>) {
        if !ctx.playing || ctx.ticks_per_sample <= 0.0 {
            return (ctx.tick, None);
        }
        let tick = ctx.tick + ((frame as f64 - late as f64) * ctx.ticks_per_sample).floor() as i64;
        match self.seam {
            Some((began, reached)) if tick < began => (reached - (began - tick), Some(frame_of(ctx, began, late))),
            Some(_) => {
                // Everything heard from here is past it.
                self.seam = None;
                (tick, None)
            }
            None => (tick, None),
        }
    }
}

/// The first frame whose sound was heard at or after `tick`.
pub(super) fn frame_of(ctx: &FxContext<'_>, tick: i64, late: usize) -> usize {
    let frames = (tick - ctx.tick) as f64 / ctx.ticks_per_sample + late as f64;
    frames.ceil().max(0.0) as usize
}
