//! Exact fractions of a cycle.
//!
//! A pattern's times are thirds, fifths and sevenths of a bar as often as
//! halves, and whether one event starts exactly where another ends decides
//! whether it is heard — so the evaluator counts in fractions, never in
//! floating point. Every operation is checked: a pattern nested deep enough
//! to overflow answers "too fine" rather than wrapping or panicking.

use std::cmp::Ordering;

/// A fraction in lowest terms, the denominator always positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rat {
    n: i64,
    d: i64,
}

pub(super) fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

impl Rat {
    pub const ZERO: Self = Self { n: 0, d: 1 };
    pub const ONE: Self = Self { n: 1, d: 1 };

    #[must_use]
    pub const fn int(n: i64) -> Self {
        Self { n, d: 1 }
    }

    /// `n / d` in lowest terms, or `None` when it does not fit or `d` is 0.
    #[must_use]
    pub fn new(n: i128, d: i128) -> Option<Self> {
        if d == 0 {
            return None;
        }
        let g = gcd(n, d).max(1);
        let (mut n, mut d) = (n / g, d / g);
        if d < 0 {
            (n, d) = (-n, -d);
        }
        Some(Self { n: i64::try_from(n).ok()?, d: i64::try_from(d).ok()? })
    }

    #[must_use]
    pub fn add(self, o: Self) -> Option<Self> {
        let (a, b, c, d) = (i128::from(self.n), i128::from(self.d), i128::from(o.n), i128::from(o.d));
        Self::new(a.checked_mul(d)?.checked_add(c.checked_mul(b)?)?, b.checked_mul(d)?)
    }

    #[must_use]
    pub fn sub(self, o: Self) -> Option<Self> {
        self.add(Self { n: o.n.checked_neg()?, d: o.d })
    }

    #[must_use]
    pub fn mul(self, o: Self) -> Option<Self> {
        let (a, b, c, d) = (i128::from(self.n), i128::from(self.d), i128::from(o.n), i128::from(o.d));
        Self::new(a.checked_mul(c)?, b.checked_mul(d)?)
    }

    #[must_use]
    pub fn div(self, o: Self) -> Option<Self> {
        self.mul(Self::new(i128::from(o.d), i128::from(o.n))?)
    }

    /// The whole cycle this time is in.
    #[must_use]
    pub fn floor(self) -> i64 {
        self.n.div_euclid(self.d)
    }

    /// The first whole cycle at or after this time.
    #[must_use]
    pub fn ceil(self) -> i64 {
        -(-self.n).div_euclid(self.d)
    }

    #[must_use]
    pub fn is_positive(self) -> bool {
        self.n > 0
    }

    /// This time as a number of `unit`s, rounded to the nearest: a cycle's
    /// fraction as ticks of a bar `unit` ticks long.
    #[must_use]
    pub fn scaled_round(self, unit: i64) -> i64 {
        let x = i128::from(self.n) * i128::from(unit);
        let d = i128::from(self.d);
        // Half away from zero is never needed — times are never negative —
        // so half up.
        ((2 * x + d).div_euclid(2 * d)) as i64
    }

    #[must_use]
    pub fn parts(self) -> (i64, i64) {
        (self.n, self.d)
    }
}

impl Ord for Rat {
    fn cmp(&self, o: &Self) -> Ordering {
        (i128::from(self.n) * i128::from(o.d)).cmp(&(i128::from(o.n) * i128::from(self.d)))
    }
}

impl PartialOrd for Rat {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_stay_exact_and_in_lowest_terms() {
        let third = Rat::new(1, 3).unwrap();
        assert_eq!(third.add(third).unwrap().add(third).unwrap(), Rat::ONE);
        assert_eq!(Rat::new(2, -4).unwrap().parts(), (-1, 2));
        assert_eq!(Rat::new(7, 2).unwrap().floor(), 3);
        assert_eq!(Rat::new(7, 2).unwrap().ceil(), 4);
        assert_eq!(Rat::int(3).ceil(), 3);
        assert_eq!(Rat::new(-1, 2).unwrap().floor(), -1);
        assert_eq!(Rat::new(1, 3).unwrap().scaled_round(3840), 1280);
        assert_eq!(Rat::new(1, 7).unwrap().scaled_round(3840), 549);
        assert!(Rat::new(1, 3).unwrap() < Rat::new(1, 2).unwrap());
        assert_eq!(Rat::new(1, 0), None);
    }

    #[test]
    fn overflow_answers_none_rather_than_wrapping() {
        let huge = Rat::int(i64::MAX);
        assert_eq!(huge.mul(huge), None);
        assert_eq!(huge.add(huge), None);
    }
}
