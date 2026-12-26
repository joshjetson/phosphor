//! A switch as a knob: how both Junos store a stepped control in the same
//! 0..1 parameter block as their sliders.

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
pub(super) fn knob_for(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count as f32
}
