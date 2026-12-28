//! The smallest value over a sliding window, in constant time per sample,
//! and the ring of required gains it slides over.
//!
//! The deque is Lemire's (2006): it keeps only the values that could still
//! be a window's minimum, oldest first and rising. A new value pops every
//! one at its back that it is no larger than — they can never be the
//! minimum again while it is in the window — and the front leaves when it
//! falls out of the window. Each value is pushed once and popped at most
//! once, so a window of `W` costs at most two comparisons a sample
//! amortised, and over a block of `B` samples at most `B + W`: bounded, and
//! never a rescan of the window. Fixed arrays sized when the rate is set,
//! so nothing grows on the audio thread.

/// A monotonic deque over `(index, value)`, the front its window's minimum.
#[derive(Debug, Clone)]
pub(super) struct MinDeque {
    index: Box<[u64]>,
    value: Box<[f32]>,
    mask: usize,
    head: usize,
    len: usize,
}

impl MinDeque {
    /// Room for a window of up to `window` values.
    pub(super) fn new(window: usize) -> Self {
        let capacity = (window + 1).next_power_of_two();
        Self { index: vec![0; capacity].into_boxed_slice(), value: vec![0.0; capacity].into_boxed_slice(), mask: capacity - 1, head: 0, len: 0 }
    }

    pub(super) fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    /// Value `v` at `index`, then everything older than `oldest` dropped.
    /// Indices must rise by one a push.
    #[inline]
    pub(super) fn push(&mut self, index: u64, v: f32, oldest: u64) {
        while self.len > 0 && self.value[(self.head + self.len - 1) & self.mask] >= v {
            self.len -= 1;
        }
        let at = (self.head + self.len) & self.mask;
        self.index[at] = index;
        self.value[at] = v;
        self.len += 1;
        while self.index[self.head] < oldest {
            self.head = (self.head + 1) & self.mask;
            self.len -= 1;
        }
    }

    /// The window's minimum. A window always holds its newest value, so this
    /// is never asked of an empty deque.
    #[inline]
    pub(super) fn min(&self) -> f32 {
        self.value[self.head]
    }
}

/// Every sample's required gain, and the ceiling it was worked out
/// against, kept long enough to rebuild a style's window from and for the
/// belt to know what line each outgoing sample was held to.
#[derive(Debug, Clone)]
pub(super) struct GainRing {
    gain: Box<[f32]>,
    ceiling: Box<[f32]>,
    mask: usize,
}

impl GainRing {
    /// Room to look `depth` samples back.
    pub(super) fn new(depth: usize) -> Self {
        let capacity = (depth + 1).next_power_of_two();
        Self { gain: vec![1.0; capacity].into_boxed_slice(), ceiling: vec![1.0; capacity].into_boxed_slice(), mask: capacity - 1 }
    }

    /// How far back a read may reach.
    pub(super) fn depth(&self) -> usize {
        self.mask
    }

    /// Back to no reduction, every past ceiling `ceiling`.
    pub(super) fn clear(&mut self, ceiling: f32) {
        self.gain.fill(1.0);
        self.ceiling.fill(ceiling);
    }

    #[inline]
    pub(super) fn write(&mut self, index: u64, gain: f32, ceiling: f32) {
        let at = index as usize & self.mask;
        self.gain[at] = gain;
        self.ceiling[at] = ceiling;
    }

    #[inline]
    pub(super) fn gain(&self, index: u64) -> f32 {
        self.gain[index as usize & self.mask]
    }

    #[inline]
    pub(super) fn ceiling(&self, index: u64) -> f32 {
        self.ceiling[index as usize & self.mask]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The deque's minimum is the window's minimum at every step, checked
    /// against a plain scan on a rough signal and several widths.
    #[test]
    fn the_deque_is_the_windows_minimum() {
        let mut seed = 7u64;
        let values: Vec<f32> = (0..5_000)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (seed >> 40) as f32 / (1u64 << 24) as f32
            })
            .collect();
        for width in [1usize, 2, 7, 64, 1000] {
            let mut deque = MinDeque::new(width);
            for (i, &v) in values.iter().enumerate() {
                let oldest = (i + 1).saturating_sub(width) as u64;
                deque.push(i as u64, v, oldest);
                let scan = values[oldest as usize..=i].iter().copied().fold(f32::INFINITY, f32::min);
                assert_eq!(deque.min(), scan, "width {width} at {i}");
            }
        }
    }
}
