//! Frequency modulation, as phase modulation in the way of the classic
//! two-operator patches: a sine carrier whose phase a sine modulator
//! pushes, the index rising across the table, at whole-number ratios so
//! every frame is one cycle of the note; an operator modulating itself;
//! and two modulators at once.

use std::f64::consts::TAU;

use phosphor_plugin::wavetable::Wavetable;

use super::drawn;
use crate::wavetable::table::build::{from_cycles, DRAWN};

/// The highest modulation index a sweep reaches: bright, still musical.
const TOP_INDEX: f64 = 8.0;

/// A carrier at the note, its phase pushed by a modulator at `ratio`
/// times the note, the index rising from nothing to [`TOP_INDEX`].
fn pm(name: &str, count: usize, ratio: f64) -> Wavetable {
    drawn(name, count, |t, phase| (TAU * phase + TOP_INDEX * t * (TAU * ratio * phase).sin()).sin())
}

/// Modulator at the note: a sine thickening toward a buzz.
pub(super) fn fm_one(name: &str, count: usize) -> Wavetable {
    pm(name, count, 1.0)
}

/// Modulator an octave up: the hollow, reedy FM colour.
pub(super) fn fm_two(name: &str, count: usize) -> Wavetable {
    pm(name, count, 2.0)
}

/// Modulator at three times the note: the electric-piano and bell side.
pub(super) fn fm_three(name: &str, count: usize) -> Wavetable {
    pm(name, count, 3.0)
}

/// One operator modulating itself: each point's phase pushed by the point
/// before, the feedback rising from none to a saw-like buzz. Worked out
/// point by point over two cycles so the second, kept, starts settled.
pub(super) fn fm_feedback(name: &str, count: usize) -> Wavetable {
    let mut points = Vec::with_capacity(count * DRAWN);
    for f in 0..count {
        let feedback = 1.5 * f as f64 / (count - 1).max(1) as f64;
        let mut last = 0.0f64;
        for i in 0..2 * DRAWN {
            let phase = (i % DRAWN) as f64 / DRAWN as f64;
            last = (TAU * phase + feedback * last).sin();
            if i >= DRAWN {
                points.push(last);
            }
        }
    }
    from_cycles(name, &points, DRAWN, true)
}

/// Two modulators, at the note and at four times it, the second at half
/// the first's index, the index rising to five.
pub(super) fn fm_two_mods(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let index = 5.0 * t;
        (TAU * phase + index * (TAU * phase).sin() + 0.5 * index * (TAU * 4.0 * phase).sin()).sin()
    })
}
