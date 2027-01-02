//! The corrector: a resampler that skips or repeats whole periods.
//!
//! The method of the 1998 pitch-correction patent, long expired: the voice
//! is read back at the ratio wanted — exact pitch, a tape running faster
//! or slower — and when the read head drifts too far from where it should
//! be it jumps by exactly one of the voice's periods, which lands it on
//! the same point of the waveform a cycle away. A short crossfade covers
//! the join. Nothing here knows what the voice is saying, so nothing can
//! smear it; the formants move with the pitch, a few percent for the
//! corrections Tune makes.
//!
//! The head is kept within half a period of a fixed delay — the declared
//! latency — so the delay it adds is, on average, exactly that for any
//! pitch: a fast voice jumps often, a slow one seldom, and the track stays
//! where the mix expects it, give or take half a period.

/// The crossfade over a join, seconds — or one period, if that is shorter.
const JOIN_SECONDS: f64 = 0.002;

/// The furthest a correction shifts, semitones either way: a tritone, so a
/// played note — a pitch class, never more than six semitones from the
/// voice — is always reached. The ring's margins are sized for it, in
/// every setting, so the delay never moves with what the notes are.
pub(super) const MOST_SHIFT: f64 = 6.0;

/// The furthest a correction to the song's notes shifts: past any scale's
/// widest gap and a vibrato doubled, and no further — a voice further
/// than that from every note of the song is singing something else.
pub(super) const SONG_SHIFT: f64 = 4.0;

/// Samples of margin the read head keeps behind the newest sample at its
/// nearest, for a join at the fastest ratio and the interpolator's reach
/// ahead.
pub(super) fn margin(fs: f64) -> usize {
    let join = (JOIN_SECONDS * fs).round();
    (join * ((MOST_SHIFT / 12.0).exp2() - 1.0)).ceil() as usize + 4
}

/// Two channels read as one voice.
#[derive(Debug, Clone)]
pub(super) struct Engine {
    left: Vec<f32>,
    right: Vec<f32>,
    mask: usize,
    /// Samples written since the start: the newest is `written - 1`.
    written: u64,
    /// Where the head reads, as a sample index with a fraction.
    read: f64,
    /// The head it is fading from, how far through the fade, and how long.
    leaving: Option<(f64, u32, u32)>,
    join: u32,
    /// The delay the head stays near, samples.
    centre: f64,
    /// Samples since the last one in that was not silence, up to the ring.
    quiet: usize,
}

/// Four-point Hermite between `x1` and `x2`, `f` of the way.
#[inline]
fn hermite(x0: f64, x1: f64, x2: f64, x3: f64, f: f64) -> f64 {
    let c1 = 0.5 * (x2 - x0);
    let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
    let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
    ((c3 * f + c2) * f + c1) * f + x1
}

impl Engine {
    /// At `fs`, for delays up to `deepest` samples. Allocates.
    pub fn new(fs: f64, deepest: usize) -> Self {
        let join = (JOIN_SECONDS * fs).round().max(1.0) as u32;
        // The deepest delay, a period past it either way, a join's drift,
        // and the interpolator's reach.
        let len = (2 * deepest + join as usize + 16).next_power_of_two();
        Self { left: vec![0.0; len], right: vec![0.0; len], mask: len - 1, written: 0, read: 0.0, leaving: None, join, centre: 0.0, quiet: len }
    }

    /// Empty, with the head `delay` behind.
    pub fn clear(&mut self, delay: usize) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.written = 0;
        self.centre = delay as f64;
        self.read = -self.centre;
        self.leaving = None;
        self.quiet = self.left.len();
    }

    /// Move the head to a new delay, crossfading over `frames` from where
    /// it was.
    pub fn retime(&mut self, delay: usize, frames: u32) {
        self.leaving = Some((self.read, 0, frames.max(1)));
        self.centre = delay as f64;
        self.read = self.written as f64 - 1.0 - self.centre;
    }

    /// The input `delay` samples ago, exactly: the dry the wet lines up with.
    #[inline]
    pub fn dry(&self, delay: usize) -> (f32, f32) {
        let at = self.written.wrapping_sub(1 + delay as u64) as usize & self.mask;
        (self.left[at], self.right[at])
    }

    #[inline]
    fn at(&self, pos: f64) -> (f64, f64) {
        let i = pos.floor();
        let f = pos - i;
        let i = i as i64;
        let tap = |k: i64| {
            let j = (i + k) as usize & self.mask;
            (f64::from(self.left[j]), f64::from(self.right[j]))
        };
        let (a, b, c, d) = (tap(-1), tap(0), tap(1), tap(2));
        if f == 0.0 {
            return b;
        }
        (hermite(a.0, b.0, c.0, d.0, f), hermite(a.1, b.1, c.1, d.1, f))
    }

    /// One frame in, and the corrected frame out: the head read at `ratio`,
    /// jumping by `period` samples when it strays half a period from its
    /// delay.
    #[inline]
    pub fn next(&mut self, left: f32, right: f32, ratio: f64, period: f64) -> (f64, f64) {
        let w = self.written as usize & self.mask;
        self.left[w] = left;
        self.right[w] = right;
        self.written += 1;
        self.quiet = if left == 0.0 && right == 0.0 { (self.quiet + 1).min(self.left.len()) } else { 0 };
        let newest = self.written as f64 - 1.0;
        if self.leaving.is_none() {
            let strayed = newest - self.read - self.centre;
            if strayed.abs() > 0.5 * period {
                let join = self.join.min(period as u32).max(1);
                self.leaving = Some((self.read, 0, join));
                // Behind by too much, a period on; too near, a period back.
                self.read += strayed.signum() * period;
            }
        }
        let mut out = self.at(self.read);
        if let Some((from, done, length)) = self.leaving {
            let old = self.at(from);
            // Equal gain under a raised cosine: the two heads read the same
            // waveform a period apart, so they add in phase.
            let t = f64::from(done + 1) / f64::from(length);
            let w = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
            out = (old.0 + w * (out.0 - old.0), old.1 + w * (out.1 - old.1));
            self.leaving = (done + 1 < length).then_some((from + ratio, done + 1, length));
        }
        self.read += ratio;
        out
    }

    /// `frames` of silence through an engine holding nothing but silence,
    /// its head at rest: only where it stands moves.
    pub fn rest(&mut self, frames: usize) {
        self.written += frames as u64;
        self.read += frames as f64;
    }

    /// Whether it holds nothing but silence and no join is under way.
    pub fn is_silent(&self) -> bool {
        self.quiet >= self.left.len() && self.leaving.is_none()
    }
}
