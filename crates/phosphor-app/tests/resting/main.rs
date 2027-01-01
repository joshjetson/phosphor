//! Every instrument and every effect rests without changing a sample.
//!
//! Each is made twice. One is run every block, as the mix ran everything
//! before resting existed; the other is run the way the mix runs it now,
//! through `phosphor_core::rest`, which lets it rest whenever it says it is
//! at rest. Both are played the same: a chord or a burst, a long silence,
//! a knob turned in the silence, then another chord or burst struck in the
//! middle of a block. Every sample of the two must be the same, and the
//! ones that are meant to rest must have rested.
//!
//! Blocks of changing lengths, so nothing can lean on where blocks fall.
//! What the two kinds share is here; each kind's playing is in its own file.

mod effects;
mod instruments;
mod songs;

const RATE: f64 = 48_000.0;
const MAX_BLOCK: usize = 512;
const LENGTHS: [usize; 5] = [256, 64, 113, 512, 200];

fn seconds(s: f64) -> usize {
    (s * RATE) as usize
}

/// The two copies' samples, held side by side.
#[derive(Default)]
struct Compare {
    frame: usize,
    rested: usize,
    first_rest: Option<usize>,
}

impl Compare {
    /// The silence being waited through starts here: its rests are counted
    /// afresh. Answers the frame it starts at.
    fn start_silence(&mut self) -> usize {
        self.rested = 0;
        self.first_rest = None;
        self.frame
    }

    fn block(&mut self, what: &str, a: [&[f32]; 2], b: [&[f32]; 2], rested: bool) {
        for side in 0..2 {
            for (i, (x, y)) in a[side].iter().zip(b[side]).enumerate() {
                assert!(
                    x.to_bits() == y.to_bits(),
                    "{what}: resting changed the sound at frame {} (side {side}): {x:e} against {y:e}",
                    self.frame + i
                );
            }
        }
        if rested {
            self.rested += a[0].len();
            self.first_rest.get_or_insert(self.frame);
        }
        self.frame += a[0].len();
    }
}

struct Pair<T: ?Sized> {
    awake: Box<T>,
    resting: Box<T>,
    length: usize,
}

impl<T: ?Sized> Pair<T> {
    fn next_len(&mut self, left: usize) -> usize {
        self.length = (self.length + 1) % LENGTHS.len();
        LENGTHS[self.length].min(left)
    }
}
/// How long a silence is waited through: a second past when the thing is
/// meant to have rested, or two seconds for one that never rests — still
/// held to every sample.
fn wait(within: Option<f64>) -> usize {
    seconds(within.map_or(2.0, |w| w + 1.0))
}
