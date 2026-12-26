//! The two shapes a panel knob most often turns into, one copy for the
//! crate: a range where equal turns are equal ratios, and a knob whose
//! middle is zero.
//!
//! The drum rack, the TEO-5, the phosphor synth and the CS-80 each carried
//! their own; they share these now and render bit for bit as they did.

/// `low` at the bottom of the knob, `high` at the top, evenly in ratio
/// between: what a time, a rate or a corner has to be to feel even under the
/// hand. A knob past either end is held at it.
#[inline]
#[must_use]
pub(crate) fn geometric(low: f64, high: f64, knob: f64) -> f64 {
    low * (high / low).powf(knob.clamp(0.0, 1.0))
}

/// A centre-zero knob as −1..1: the middle is nothing, the ends are full
/// either way.
#[inline]
#[must_use]
pub(crate) fn bipolar(knob: f64) -> f64 {
    (knob - 0.5) * 2.0
}
