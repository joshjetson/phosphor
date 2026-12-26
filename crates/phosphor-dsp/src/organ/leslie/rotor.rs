//! A rotor's geometry: where its mouth points, how far that is from a
//! microphone, and so how late and how loud the sound arrives.
//!
//! The Doppler shift is the distance changing (Smith, Serafin, Abel and
//! Berners, DAFx-02): the mouth swings toward a microphone and away, the
//! path shortens and lengthens, and a read from a delay line at that
//! distance's delay is the shifted sound. The same angle sets the level, a
//! mouth facing away being quieter.
//!
//! The angle turns as a unit vector rotated a little each sample, so a
//! sample costs a few multiplies and no trigonometry: the small rotation is
//! a short series (exact to 1e-13 at a fast horn's 0.9 milliradian a
//! sample), and the vector is pulled back to unit length each block.

use std::f64::consts::TAU;

/// Sound's speed in air, metres a second.
pub(crate) const SOUND: f64 = 343.0;

/// A microphone's place round the cabinet, as the cosine and sine of its
/// angle from the front.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mic {
    cos: f64,
    sin: f64,
}

impl Mic {
    pub(crate) fn at(radians: f64) -> Self {
        Self { cos: radians.cos(), sin: radians.sin() }
    }
}

/// A rotor's angle, as a unit vector.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rotor {
    cos: f64,
    sin: f64,
}

impl Rotor {
    /// Pointing at the front.
    pub(crate) const FRONT: Self = Self { cos: 1.0, sin: 0.0 };

    /// Turn by `turns` of a revolution: a sample's worth.
    #[inline]
    pub(crate) fn turn(&mut self, turns: f64) {
        let angle = TAU * turns;
        let a2 = angle * angle;
        let (c, s) = (1.0 - a2 * 0.5 + a2 * a2 / 24.0, angle * (1.0 - a2 / 6.0));
        (self.cos, self.sin) = (self.cos * c - self.sin * s, self.sin * c + self.cos * s);
    }

    /// Back to unit length, once a block, against the turns' rounding.
    pub(crate) fn true_up(&mut self) {
        let length = self.cos.hypot(self.sin);
        self.cos /= length;
        self.sin /= length;
    }

    /// The cosine of the angle between the mouth and `mic`: 1 facing it,
    /// −1 facing away.
    #[inline]
    #[must_use]
    pub(crate) fn facing(&self, mic: Mic) -> f64 {
        self.cos * mic.cos + self.sin * mic.sin
    }
}

/// How far a mouth `radius` from the axis is from a microphone `distance`
/// from it, the two at `facing` (a cosine) to each other.
#[inline]
#[must_use]
pub(crate) fn path(facing: f64, radius: f64, distance: f64) -> f64 {
    (distance * distance + radius * radius - 2.0 * distance * radius * facing).max(0.0).sqrt()
}

/// A level between `away` (the mouth turned from the microphone) and 1
/// (facing it), for a mouth at `facing`.
#[inline]
#[must_use]
pub(crate) fn beam(facing: f64, away: f64) -> f64 {
    away + (1.0 - away) * 0.5 * (1.0 + facing)
}
