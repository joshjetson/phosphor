//! A converter's word: a sample rounded to so many bits.
//!
//! One in the crate, for everything that stores one — the drum machines'
//! ROMs and the vintage sampler effect's converter alike.

/// `x` rounded to `bits`, two's complement, clipped at the word's ends.
///
/// Where it is applied is the caller's business and usually the whole
/// point. On the drum machines the envelope generator is *after* the
/// converter, so the quantisation noise is multiplied by the envelope along
/// with the signal and decays with the note; quantise after the VCA instead
/// and the same step size leaves a constant fizz under everything, which is
/// what a bit-crusher on a synthesized voice does and not what those
/// instruments do.
#[must_use]
pub(crate) fn quantize(x: f64, bits: u32) -> f64 {
    quantize_steps(x, f64::from(1u32 << (bits - 1)))
}

/// `x` rounded to a grid of `steps` levels a unit, clipped at the word's
/// ends: [`quantize`] for a word of any size, whole bits or not — a
/// bit-crusher's depth swept smoothly passes through the fractions.
#[must_use]
pub(crate) fn quantize_steps(x: f64, steps: f64) -> f64 {
    (x * steps).round().clamp(-steps, steps - 1.0) / steps
}
