//! The envelope shapes the recorded kits write their sounds with.
//!
//! Every decay in Basement Twelve and Platinum Era is quoted the way a
//! producer hears it — how long until the sound has fallen 40 dB, which is
//! about where it leaves a mix — so the two kits share one way of turning
//! that figure into a curve.

/// An exponential that falls 40 dB in `d` seconds.
pub(crate) fn fall(t: f64, d: f64) -> f64 {
    (-4.605_170 * t / d).exp()
}

/// A linear rise over `a` seconds.
pub(crate) fn rise(t: f64, a: f64) -> f64 {
    (t / a).min(1.0)
}

/// A frequency held under a word rate's Nyquist, for a filter whose corner
/// would otherwise fold past it — on a pitched-down recording, or with the
/// pitch slider up.
pub(crate) fn under(hz: f64, fs: f64) -> f64 {
    hz.min(fs * 0.45)
}
