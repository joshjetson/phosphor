//! The unison stack: where each of up to sixteen voices of one oscillator
//! sits in pitch and in the stereo image, and how loud, as pure arithmetic
//! of the panel.
//!
//! # The law
//!
//! Voice `i` of `n` has a place `x = 2i/(n − 1) − 1`, from −1 (the flattest)
//! to +1 (the sharpest), symmetric about the note. Its detune in cents is
//! `detune · curve(x)`: the spread knob at zero leaves the places evenly
//! spaced, as Ableton's Classic unison does, and turning it up bends them
//! through the power curve `(e^{p|x|} − 1)/(e^p − 1)` — the shape Vital
//! publishes for its stack — so the voices crowd the centre and the outer
//! two stand apart.
//!
//! Neighbours in pitch alternate sides, so a ± pair always splits left and
//! right, each as far from the centre as it is from the note in pitch, by
//! the width. The voices nearest the note are the centre and the rest the
//! sides; blend crosses the two at equal power, and the stack is scaled by
//! `1/√(Σ gain²)`, so a stack of random-phase voices is as loud as one
//! voice whatever the count and the blend.

use crate::wavetable::curves::power_scale;

/// The most voices one oscillator stacks.
pub const MAX_UNISON: usize = 16;

/// How far the spread knob bends the places at the top of its travel: the
/// power curve's exponent.
const SPREAD_EXPONENT: f64 = 6.0;

/// One oscillator's stack for a note, worked out once a control tick: each
/// voice's pitch ratio and its two channel gains.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stack {
    pub count: usize,
    pub ratios: [f64; MAX_UNISON],
    pub left: [f32; MAX_UNISON],
    pub right: [f32; MAX_UNISON],
    /// Each voice's place in the stack, −1 to 1: what unison spread moves
    /// it across the table by.
    pub places: [f32; MAX_UNISON],
    /// The sharpest voice's ratio: what the oscillator's band is chosen
    /// for, so no voice of the stack passes the partial limit.
    pub widest: f64,
    /// What it was made from: a voice makes it again only when these move.
    pub settings: Settings,
}

/// What a stack is made from: the panel's unison controls in their units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub count: usize,
    /// The outer voices' detune, in cents.
    pub cents: f64,
    /// 0 even, 1 crowded at the centre.
    pub spread: f64,
    /// 0 every voice at the centre, 1 the centre voice alone audible.
    pub blend: f64,
    /// 0 mono, 1 the outer voices hard left and right.
    pub width: f64,
    /// The oscillator's own pan, −1 to 1, where the stack is centred.
    pub pan: f64,
}

/// Voice `i`'s place among `count`, −1 to 1; 0 for a voice alone.
#[must_use]
pub fn place(i: usize, count: usize) -> f64 {
    if count <= 1 {
        0.0
    } else {
        2.0 * i as f64 / (count - 1) as f64 - 1.0
    }
}

/// A place bent by the spread knob: the sign kept, the size through the
/// power curve.
#[must_use]
pub fn bent(x: f64, spread: f64) -> f64 {
    power_scale(x.abs(), spread * SPREAD_EXPONENT).copysign(x)
}

/// Whether voice `i` of `count` is one of the centre voices: the one at
/// the note when the count is odd, the two either side of it when even.
#[must_use]
pub fn is_centre(i: usize, count: usize) -> bool {
    let twice = 2 * i + 1;
    twice == count || twice + 1 == count || twice == count + 1
}

/// The equal-power gains for a pan of −1 (left) to 1 (right).
#[must_use]
pub fn pan_gains(pan: f64) -> (f64, f64) {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
    (angle.cos(), angle.sin())
}

impl Stack {
    #[must_use]
    pub fn new(s: Settings) -> Self {
        let count = s.count.clamp(1, MAX_UNISON);
        let mut stack = Self {
            count,
            ratios: [1.0; MAX_UNISON],
            left: [0.0; MAX_UNISON],
            right: [0.0; MAX_UNISON],
            places: [0.0; MAX_UNISON],
            widest: 1.0,
            settings: s,
        };
        let (centre, side) = pan_gains(2.0 * s.blend.clamp(0.0, 1.0) - 1.0);
        let level = |i: usize| if count == 1 || is_centre(i, count) { centre } else { side };
        let power: f64 = (0..count).map(|i| level(i).powi(2)).sum();
        // A lone voice, or a stack of nothing but centre voices, is always
        // whole: there is nothing for the blend to cross to.
        let norm = if power > 0.0 && count > 2 { 1.0 / power.sqrt() } else { 1.0 / (count as f64).sqrt() };
        for i in 0..count {
            stack.places[i] = place(i, count) as f32;
            let x = bent(place(i, count), s.spread);
            stack.ratios[i] = (x * s.cents / 1_200.0).exp2();
            // Alternate sides by voice, each as far out as it is in pitch.
            let side_sign = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
            let (l, r) = pan_gains(s.pan + side_sign * x.abs() * s.width);
            let gain = if count > 2 { level(i) * norm } else { norm };
            stack.left[i] = (gain * l) as f32;
            stack.right[i] = (gain * r) as f32;
        }
        stack.widest = stack.ratios[..count].iter().copied().fold(1.0, f64::max);
        stack
    }
}
