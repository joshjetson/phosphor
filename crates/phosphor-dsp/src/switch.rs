//! A switch as a knob: how every instrument stores a stepped control — a
//! waveform, a bank, a drawbar set — in the same 0..1 parameter block as its
//! sliders, and how a key steps it.
//!
//! One copy for the crate. Each instrument used to carry its own, the same
//! arithmetic written nine times.

/// One knob into one of `count` equal steps.
///
/// Total by construction: `params` is public, so the knob can arrive as
/// anything at all. The float-to-int cast saturates in both directions and
/// turns NaN into zero, so every input lands on a real position. A `const
/// fn`, so a panel's defaults can be read through it at compile time.
#[must_use]
pub(crate) const fn selector(value: f32, count: usize) -> usize {
    let step = (value * (count as f32 - 0.01)) as usize;
    if step >= count {
        count - 1
    } else {
        step
    }
}

/// The knob position in the middle of step `index` of `count` — the one
/// position in the step that no amount of float rounding can push into a
/// neighbour. The inverse of [`selector`].
#[must_use]
pub(crate) const fn knob_for(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) / count as f32
}

/// [`knob_for`], with an index past the end taken as the last position:
/// what a patch knob is set to from outside the panel.
#[must_use]
pub(crate) fn knob_at(index: usize, count: usize) -> f32 {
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
#[must_use]
pub(crate) fn step(value: f32, count: Option<usize>, up: bool) -> f32 {
    let Some(count) = count else { return value };
    let current = selector(value, count);
    knob_for(if up { (current + 1).min(count - 1) } else { current.saturating_sub(1) }, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every position's own knob reads back as that position, and a step
    /// walks the switch one position at a time to each end and stops there.
    #[test]
    fn a_switch_reads_back_and_steps_end_to_end() {
        for count in [2, 3, 6, 56, 128] {
            for index in 0..count {
                assert_eq!(selector(knob_for(index, count), count), index);
            }
            let mut value = 0.0;
            for expected in 1..count {
                value = step(value, Some(count), true);
                assert_eq!(selector(value, count), expected);
            }
            assert_eq!(selector(step(value, Some(count), true), count), count - 1);
            assert_eq!(knob_at(count + 5, count), knob_for(count - 1, count));
        }
        assert_eq!(step(0.37, None, true), 0.37);
        for odd in [f32::NAN, -1.0, 2.0, f32::INFINITY] {
            assert!(selector(odd, 4) < 4);
        }
    }
}
