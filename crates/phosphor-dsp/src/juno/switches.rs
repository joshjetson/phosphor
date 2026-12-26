//! A switch as a knob: how both Junos store a stepped control in the same
//! 0..1 parameter block as their sliders, and the words both panels print
//! on the switches they share.

/// One knob into one of `count` equal steps.
///
/// Total by construction: `params` is public, so the knob can arrive as
/// anything at all. The float-to-int cast saturates in both directions and
/// turns NaN into zero, so every input lands on a real position.
pub(super) fn selector(value: f32, count: usize) -> usize {
    ((value * (count as f32 - 0.01)) as usize).min(count - 1)
}

/// The knob position in the middle of step `index` of `count` — the one
/// position in the step that no amount of float rounding can push into a
/// neighbour. The inverse of [`selector`].
pub(super) const fn knob_for(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count as f32
}

/// [`knob_for`], with an index past the end taken as the last position:
/// what a patch knob is set to from outside the panel.
pub(super) fn knob_at(index: usize, count: usize) -> f32 {
    knob_for(index.min(count - 1), count)
}

/// The knob position one step up or down from `value` on a control with
/// `count` positions, or `value` unchanged where `count` is `None` (a
/// slider, which a keypress does not step).
///
/// Steps by *index* rather than by adding a fraction of the travel. Adding
/// 1/56 of the range 56 times does not arrive at 1.0 — the error is a few ulps
/// either way, and a step boundary missed by one ulp is a keypress that
/// visibly does nothing. The DX7's bank knob stalled that way.
pub(super) fn step(value: f32, count: Option<usize>, up: bool) -> f32 {
    let Some(count) = count else { return value };
    let current = selector(value, count);
    knob_for(if up { (current + 1).min(count - 1) } else { current.saturating_sub(1) }, count)
}

// The labels the two panels share, switch for switch.

pub(super) const OFF_ON: [&str; 2] = ["off", "on"];
pub(super) const RANGE: [&str; 3] = ["16'", "8'", "4'"];
pub(super) const ENV_POLARITY: [&str; 2] = ["norm", "inv"];
pub(super) const VCA: [&str; 2] = ["ENV", "GATE"];
pub(super) const CHORUS: [&str; 4] = ["off", "I", "II", "I+II"];
