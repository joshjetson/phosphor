//! A delay line with a fractional read, for anything that reads a signal back
//! from a moving point: the delay effect's heads, and the organ's Leslie,
//! whose rotating horn is a read head swept by the horn's distance from each
//! microphone.
//!
//! Moved here out of the delay effect unchanged, so the delay renders bit for
//! bit as it did before.

/// Below this a written sample is stored as exact zero: a line left ringing
/// down would otherwise fill with subnormal numbers, which are slow on some
/// processors.
const DENORMAL_FLOOR: f64 = crate::filter::LET_GO;

/// A delay line with a fractional read.
///
/// `pos` is where the *next* sample goes, so a delay of `m` samples is a read
/// of `tap(m)`: everything reads before it writes, which is one rule rather
/// than two off-by-one conventions to get wrong. The capacity is a power of
/// two so wrapping a read index is one `AND` — worth the memory on a structure
/// that is read up to six times a frame.
pub(crate) struct Line {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
    /// The largest `back` a read may ask for and still have its four taps
    /// inside the buffer.
    limit: f64,
    /// How many zeros have been written in a row: once it reaches the
    /// capacity the whole line is silence, known without reading it.
    zeros: usize,
}

impl Line {
    pub(crate) fn new(len: usize) -> Self {
        let capacity = len.max(16).next_power_of_two();
        Self {
            buf: vec![0.0; capacity],
            mask: capacity - 1,
            pos: 0,
            limit: (capacity - 3) as f64,
            zeros: capacity,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
        self.zeros = self.buf.len();
    }

    #[inline]
    pub(crate) fn write(&mut self, x: f64) {
        let v = x as f32;
        let stored = if f64::from(v).abs() < DENORMAL_FLOOR { 0.0 } else { v };
        self.buf[self.pos] = stored;
        self.pos = (self.pos + 1) & self.mask;
        self.zeros = if stored == 0.0 { self.zeros.saturating_add(1) } else { 0 };
    }

    /// Whether every sample in the line is zero: every read is silence,
    /// and a line of silence is the same whichever slot is written next,
    /// so one that rests need not move.
    pub(crate) fn is_silent(&self) -> bool {
        self.zeros >= self.buf.len()
    }

    /// A fractional read, four-point third-order Lagrange.
    ///
    /// The four taps straddle the requested delay so the fraction always lands
    /// in the middle interval, which is the region where `|H| ≤ 1` and the
    /// kernel is therefore safe inside a feedback loop. Stateless, so a read
    /// head that moves costs no transient.
    #[inline]
    pub(crate) fn tap_cubic(&self, back: f64) -> f64 {
        // `max` then `min` rather than `clamp`: two instructions instead of a
        // branch, and it lands a NaN on the floor rather than in an index.
        let back = back.max(2.0).min(self.limit);
        let whole = back.floor();
        let d = back - whole;
        let base = self.pos.wrapping_sub(whole as usize);
        let mask = self.mask;
        let ym1 = f64::from(self.buf[base.wrapping_add(1) & mask]);
        let y0 = f64::from(self.buf[base & mask]);
        let y1 = f64::from(self.buf[base.wrapping_sub(1) & mask]);
        let y2 = f64::from(self.buf[base.wrapping_sub(2) & mask]);
        let c0 = -d * (d - 1.0) * (d - 2.0) / 6.0;
        let c1 = (d + 1.0) * (d - 1.0) * (d - 2.0) * 0.5;
        let c2 = -(d + 1.0) * d * (d - 2.0) * 0.5;
        let c3 = (d + 1.0) * d * (d - 1.0) / 6.0;
        c0.mul_add(ym1, c1.mul_add(y0, c2.mul_add(y1, c3 * y2)))
    }
}
