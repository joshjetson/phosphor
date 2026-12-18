//! Noise from a counter: the same seed is the same sample, so a render is
//! the same render however it is cut up. Shared by the drum rack and the
//! vintage sampler's hiss.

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
