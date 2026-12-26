//! The band-limited step every oscillator in the crate corrects its edges
//! with.
//!
//! One copy for the crate. Seven instruments used to carry their own, the
//! same two parabolas written seven times.

/// The polyBLEP correction for a unit step at phase 0, `(height/2) · r(s)`
/// with `r` the two-point residual: `t` is the phase, 0..1, and `dt` the
/// phase advanced in one sample. Add it (times half the step's height) to a
/// naive edge and the edge stops folding its harmonics back past Nyquist.
///
/// Zero away from the edge, and zero for a `dt` of nothing or less — an
/// oscillator stopped or running backwards has no edge to soften.
#[inline]
#[must_use]
pub(crate) fn poly_blep(t: f64, dt: f64) -> f64 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let s = t / dt;
        2.0 * s - s * s - 1.0
    } else if t > 1.0 - dt {
        let s = (t - 1.0) / dt;
        s * s + 2.0 * s + 1.0
    } else {
        0.0
    }
}
