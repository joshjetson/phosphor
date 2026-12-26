//! Noise from a counter: the same seed is the same sample, so a render is
//! the same render however it is cut up. Shared by the drum rack, the
//! vintage sampler's hiss, and every instrument and effect that keeps a
//! stream of its own.

/// Deterministic white noise from a seed, uniform in −1..1.
#[inline]
#[must_use]
pub(crate) fn white_noise(seed: u64) -> f64 {
    // Fast hash-based noise (no state needed beyond the seed)
    let mut x = seed;
    x ^= x >> 13;
    x = x.wrapping_mul(0x5bd1_e995_5bd1_e995);
    x ^= x >> 15;
    x = x.wrapping_mul(0x3f3f_3f3f_3f3f_3f3f);
    x ^= x >> 17;
    (x as i64 as f64) / (i64::MAX as f64)
}

/// A 32-bit avalanche mix — the finaliser from Murmur3, in the variant with
/// better statistics that appears in `splitmix`.
///
/// Every random stream built on it is a mix of a counter rather than the
/// output of a linear congruential generator, and the reason is *streams*: an
/// LCG has one cycle, so two of them with different seeds produce the same
/// sequence at different offsets, and "these two voices are independent" is
/// then a matter of how far apart the two offsets happen to be. Mixing a
/// counter with a per-stream stride gives streams that are independent by
/// construction.
#[inline]
#[must_use]
pub(crate) fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// White noise with a stream of its own, uniform in −1..1: one per voice or
/// per oscillator, so no two of them ever move together. Six coherent copies
/// of one sequence sum to 18 dB rather than 8, audible as a hard bright edge.
#[derive(Debug, Clone)]
pub(crate) struct Noise {
    state: u32,
    stride: u32,
}

impl Noise {
    pub(crate) fn new(seed: u32) -> Self {
        Self { state: mix32(seed), stride: seed | 1 }
    }

    #[inline]
    pub(crate) fn tick(&mut self) -> f64 {
        self.state = self.state.wrapping_add(self.stride);
        f64::from(mix32(self.state) >> 8) / f64::from(1u32 << 23) - 1.0
    }
}
