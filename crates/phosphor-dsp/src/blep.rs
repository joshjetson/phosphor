//! The band-limited step every oscillator in the crate corrects its edges
//! with, and the band-limited corner beside it.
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

/// The polyBLAMP correction for a corner at phase 0 — a change of slope —
/// per unit of that change in output a sample: the step's residual above
/// integrated once, `(1 + s)³ / 6` in the sample before the corner and
/// `(1 − s)³ / 6` in the sample after, `s` the distance from it in samples.
/// Add it, times the change of slope, to a naive corner and the corner's
/// harmonics stop folding back. The arguments are [`poly_blep`]'s.
#[inline]
#[must_use]
pub(crate) fn poly_blamp(t: f64, dt: f64) -> f64 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let r = 1.0 - t / dt;
        r * r * r / 6.0
    } else if t > 1.0 - dt {
        let r = 1.0 + (t - 1.0) / dt;
        r * r * r / 6.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corner's correction is the step's, summed: at every distance
    /// from the corner its slope, a sample at a time, is half the step's
    /// residual (the step's being for a height of two), and it is whole —
    /// a sixth at the corner from either side, nothing a sample away.
    #[test]
    fn the_corner_is_the_step_integrated() {
        let dt = 0.01;
        assert!((poly_blamp(0.0, dt) - 1.0 / 6.0).abs() < 1e-12);
        assert!((poly_blamp(1.0 - 1e-15, dt) - 1.0 / 6.0).abs() < 1e-9);
        assert_eq!(poly_blamp(dt, dt), 0.0);
        assert_eq!(poly_blamp(0.5, dt), 0.0);
        for i in 1..100 {
            let t = dt * f64::from(i) / 100.0;
            let h = 1e-7;
            let slope = (poly_blamp(t + h, dt) - poly_blamp(t - h, dt)) / (2.0 * h) * dt;
            assert!((slope - 0.5 * poly_blep(t, dt)).abs() < 1e-6, "at {t}: {slope} against {}", 0.5 * poly_blep(t, dt));
        }
    }
}
