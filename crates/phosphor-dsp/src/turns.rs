//! The sine and cosine of a fraction of a turn, fast enough for a hot
//! path and smooth enough to shape a phase with.
//!
//! The library's `sin` is exact and costs tens of cycles; a phase map read
//! per unison voice per sample cannot afford it, and a table read between
//! its points would put a corner at every point. This folds the turn onto
//! the quarter either side of zero — sine is symmetric about its peaks, so
//! the fold joins with the value and the slope both whole — and sums the
//! sine's own series there to the eleventh power: within 6·10⁻⁸ of the
//! true sine everywhere, for a dozen multiply-adds.

use std::f64::consts::PI;

/// The series' coefficients, `(−1)ⁿ πⁿ / n!` for the odd powers to 11.
const SERIES: [f64; 6] = {
    let pi2 = PI * PI;
    let c1 = PI;
    let c3 = -c1 * pi2 / 6.0;
    let c5 = -c3 * pi2 / 20.0;
    let c7 = -c5 * pi2 / 42.0;
    let c9 = -c7 * pi2 / 72.0;
    let c11 = -c9 * pi2 / 110.0;
    [c1, c3, c5, c7, c9, c11]
};

/// `sin(2π·t)`, for any `t`.
#[inline]
#[must_use]
pub(crate) fn sin_turns(t: f64) -> f64 {
    // A half turn either side of nothing, as a share of a half turn:
    // sin(2πt) = sin(πu).
    let mut u = 2.0 * (t - t.round());
    // Onto the quarter either side of nothing: sin(π(1 − u)) = sin(πu).
    if u > 0.5 {
        u = 1.0 - u;
    } else if u < -0.5 {
        u = -1.0 - u;
    }
    let u2 = u * u;
    let [c1, c3, c5, c7, c9, c11] = SERIES;
    u * (c1 + u2 * (c3 + u2 * (c5 + u2 * (c7 + u2 * (c9 + u2 * c11)))))
}

/// `cos(2π·t)`, for any `t`.
#[inline]
#[must_use]
pub(crate) fn cos_turns(t: f64) -> f64 {
    sin_turns(t + 0.25)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Within 6·10⁻⁸ of the library's sine and cosine across three turns,
    /// either side of nothing.
    #[test]
    fn it_is_the_sine_to_the_last_digits_that_matter() {
        let mut worst = 0.0f64;
        for i in -300_000..=300_000 {
            let t = f64::from(i) / 100_000.0;
            worst = worst.max((sin_turns(t) - (2.0 * PI * t).sin()).abs());
            worst = worst.max((cos_turns(t) - (2.0 * PI * t).cos()).abs());
        }
        assert!(worst < 6.0e-8, "{worst:e} off");
    }

    /// Where the turn folds the curve is whole: no step at the half turns,
    /// and none at the peaks the fold mirrors about.
    #[test]
    fn the_folds_leave_no_seam() {
        for at in [-0.75, -0.5, -0.25, 0.25, 0.5, 0.75] {
            let (below, above) = (sin_turns(at - 1.0e-12), sin_turns(at + 1.0e-12));
            assert!((above - below).abs() < 1.0e-9, "a step at {at}");
        }
    }
}
