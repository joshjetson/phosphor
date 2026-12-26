//! One wavetable oscillator in one voice: its unison stack's phases, and
//! the loop that reads them.
//!
//! The hot path of the instrument. Per sample: the position's place among
//! the frames once (the stack shares it), then per unison voice one read of
//! the table, a phase step, and two multiply-adds into the stereo pair.
//! Pitch is a 32-bit phase step per voice, slid across the tick in whole
//! numbers, so the phases wrap for free and every render repeats exactly.

use phosphor_plugin::wavetable::Wavetable;

use super::table::read::{read, Frames, Lanes};
use super::tick::Ramp;
use super::unison::{Stack, MAX_UNISON};
use crate::noise::white_noise;

/// A whole cycle of phase.
pub const CYCLE: f64 = 4_294_967_296.0;

/// The phase step a sample for `hz` at `sr`, held short of Nyquist.
#[must_use]
pub fn step_for(hz: f64, sr: f64) -> f64 {
    (hz / sr).clamp(0.0, 0.5) * CYCLE
}

/// One voice's oscillator: each unison voice's phase and phase step.
#[derive(Debug, Clone, Copy)]
pub struct Osc {
    phases: [u32; MAX_UNISON],
    steps: [u32; MAX_UNISON],
    /// What each step moves by a sample across this tick.
    slides: [i32; MAX_UNISON],
    /// How many voices the steps were last aimed for.
    count: usize,
}

impl Default for Osc {
    fn default() -> Self {
        Self { phases: [0; MAX_UNISON], steps: [0; MAX_UNISON], slides: [0; MAX_UNISON], count: 0 }
    }
}

impl Osc {
    /// A note begins: each unison voice at `phase` (0..1) plus up to
    /// `randomness` of a cycle drawn for it under `seed` — deterministic, so
    /// a render repeats.
    pub fn start(&mut self, phase: f64, randomness: f64, seed: u64) {
        for (u, slot) in self.phases.iter_mut().enumerate() {
            let draw = 0.5 + 0.5 * white_noise(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ u as u64);
            *slot = ((phase + randomness * draw).rem_euclid(1.0) * CYCLE) as u32;
        }
    }

    /// How many unison voices it last played.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// Aim every unison voice's step at `base` times its ratio in `stack`
    /// over the `samples` left in the tick; a note's first tick, or a stack
    /// that has grown or shrunk, lands at once (`snap`).
    pub fn aim(&mut self, stack: &Stack, base: f64, samples: usize, snap: bool) {
        self.count = stack.count;
        for u in 0..stack.count {
            let target = (base * stack.ratios[u]).clamp(0.0, CYCLE / 2.0) as u32;
            if snap || samples == 0 {
                self.steps[u] = target;
                self.slides[u] = 0;
            } else {
                let gap = i64::from(target) - i64::from(self.steps[u]);
                self.slides[u] = (gap / samples as i64) as i32;
            }
        }
    }

    /// The sharpest unison voice's step now, in cycles a sample.
    #[must_use]
    pub fn widest_step(&self, stack: &Stack) -> f64 {
        self.steps[..stack.count].iter().copied().max().map_or(0.0, |s| f64::from(s) / CYCLE)
    }

    /// `out.len()` samples of the stack, added into `out` (left, right),
    /// the position and the level slid across them. While a swapped table
    /// fades out, `before` is the old one and its share, and both are read
    /// at the same phases.
    #[inline]
    pub fn render(
        &mut self,
        now: Source<'_>,
        mut before: Option<(Source<'_>, &mut Ramp)>,
        stack: &Stack,
        position: &mut Ramp,
        level: &mut Ramp,
        (left, right): (&mut [f32], &mut [f32]),
    ) {
        let count = stack.count;
        for (l_out, r_out) in left.iter_mut().zip(right.iter_mut()) {
            let at = position.next();
            let frames = Frames::at(now.table, at);
            let gain = level.next();
            let (mut l, mut r) = (0.0f32, 0.0f32);
            match before.as_mut() {
                None => {
                    for u in 0..count {
                        let y = read(now.table, now.lanes, frames, self.phases[u]);
                        self.step(u);
                        l += y * stack.left[u];
                        r += y * stack.right[u];
                    }
                }
                Some((old, share)) => {
                    let old_frames = Frames::at(old.table, at);
                    let share = share.next();
                    for u in 0..count {
                        let y = read(now.table, now.lanes, frames, self.phases[u]);
                        let o = read(old.table, old.lanes, old_frames, self.phases[u]);
                        self.step(u);
                        let y = y + (o - y) * share;
                        l += y * stack.left[u];
                        r += y * stack.right[u];
                    }
                }
            }
            *l_out += l * gain;
            *r_out += r * gain;
        }
    }

    #[inline]
    fn step(&mut self, u: usize) {
        self.phases[u] = self.phases[u].wrapping_add(self.steps[u]);
        self.steps[u] = self.steps[u].wrapping_add_signed(self.slides[u]);
    }
}

/// A table and the lanes this tick reads it through.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub table: &'a Wavetable,
    pub lanes: &'a Lanes,
}
