//! One wavetable oscillator in one voice: its unison stack's phases, and
//! a sample of the whole stack.
//!
//! The hot path of the instrument. Per sample: the position's place among
//! the frames once (the stack shares it), then per unison voice one read of
//! the table — through the warp, when there is one — a phase step, and two
//! multiply-adds into the stereo pair. Pitch is a 32-bit phase step per
//! voice, slid across the tick in whole numbers, so the phases wrap for
//! free and every render repeats exactly.
//!
//! Oversampled, the stack runs at twice the rate — its steps halved by the
//! control tick, its band chosen for the doubled rate — and each pair of
//! samples is brought down through the crate's halfband.
//!
//! A table holds no DC, but a warped read of it can: a bent saw's mean is
//! no longer nothing. So a warped oscillator's output is taken through the
//! crate's DC blocker, its corner far under any note, or the amplifier
//! would thump the offset in and out with every note. The plain read has
//! none to block and takes no blocker.

use phosphor_plugin::wavetable::Wavetable;

use super::matrix::Spread;
use super::table::read::{read, Frames, Lanes};
use super::unison::{Stack, MAX_UNISON};
use super::warp::{Edge, Read, Shaping};
use crate::blep::{poly_blamp, poly_blep};
use crate::dc_block::DcBlock;
use crate::noise::white_noise;
use crate::oversample::Decimator;

/// A whole cycle of phase.
pub const CYCLE: f64 = 4_294_967_296.0;

/// The phase step a sample for `hz` at `sr`, held short of Nyquist.
#[must_use]
pub fn step_for(hz: f64, sr: f64) -> f64 {
    (hz / sr).clamp(0.0, 0.5) * CYCLE
}

/// One voice's oscillator: each unison voice's phase and phase step, and
/// the halfband's memory for when it runs at twice the rate.
#[derive(Debug, Clone, Copy)]
pub struct Osc {
    phases: [u32; MAX_UNISON],
    steps: [u32; MAX_UNISON],
    /// What each step moves by a sample across this tick.
    slides: [i32; MAX_UNISON],
    /// How many voices the steps were last aimed for.
    count: usize,
    /// Left, right and the mono sum the other oscillator hears, each
    /// through the halfband and through the DC blocker.
    decimators: [Decimator; 3],
    blockers: [DcBlock; 3],
}

/// The DC blocker's corner on a warped oscillator: a quarter of the lowest
/// pitch heard, which loses a quarter of a decibel (−0.26 dB) at 20 Hz.
pub const DC_CORNER_HZ: f64 = 5.0;

impl Default for Osc {
    fn default() -> Self {
        Self {
            phases: [0; MAX_UNISON],
            steps: [0; MAX_UNISON],
            slides: [0; MAX_UNISON],
            count: 0,
            decimators: [Decimator::new(); 3],
            blockers: [DcBlock::new(); 3],
        }
    }
}

/// A table and the lanes this tick reads it through.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub table: &'a Wavetable,
    pub lanes: &'a Lanes,
}

/// How far either side of a point the table's slope is taken across: a
/// point of the longest level.
const SLOPE_SPAN: f64 = 1.0 / 4096.0;

impl Source<'_> {
    /// The table at a warp's read.
    #[inline]
    fn at(&self, frames: Frames, r: Read) -> f64 {
        self.table_at(frames, r.phase) * r.gain
    }

    /// How fast a warp's read moves at its point, in output a cycle of the
    /// note: the table's own slope there, times the read's rate and gain.
    #[inline]
    fn slope(&self, frames: Frames, r: Read) -> f64 {
        let rise = self.table_at(frames, r.phase + SLOPE_SPAN) - self.table_at(frames, r.phase - SLOPE_SPAN);
        rise / (2.0 * SLOPE_SPAN) * r.rate * r.gain
    }

    /// The table at `phase` (any number of cycles).
    #[inline]
    fn table_at(&self, frames: Frames, phase: f64) -> f64 {
        let phase = (phase.rem_euclid(1.0) * CYCLE) as u32;
        f64::from(read(self.table, self.lanes, frames, phase))
    }
}

/// What one sample of an oscillator reads beside its own state: the table
/// (and while a swap fades, the old one with its share), the position and
/// where it falls in each, how far unison spread moves each voice off it,
/// the warp and its jumps, and the other oscillator's last sample.
#[derive(Clone, Copy)]
pub struct Reading<'a> {
    pub now: Source<'a>,
    pub place: Place,
    pub frames: Frames,
    pub before: Option<(Source<'a>, Frames, f32)>,
    pub shaping: Shaping,
    pub edges: [Option<Edge>; 2],
    pub other: f64,
    /// The DC blocker's pole at the session's rate.
    pub dc_pole: f64,
}

/// Where the table is read for one sample: the position, and how far
/// unison spread moves each voice off it.
#[derive(Clone, Copy)]
pub struct Place {
    pub position: f32,
    pub spread: Spread,
}

impl<'a> Reading<'a> {
    /// The reading at `place` for `shaping`, the frames and the warp's
    /// jumps worked out once for every unison voice.
    #[must_use]
    pub fn new(
        now: Source<'a>,
        before: Option<(Source<'a>, f32)>,
        place: Place,
        shaping: Shaping,
        other: f64,
        dc_pole: f64,
    ) -> Self {
        let at = place.position;
        let before = before.map(|(old, share)| (old, Frames::at(old.table, at), share));
        let frames = Frames::at(now.table, at);
        Self { now, place, frames, before, shaping, edges: shaping.edges(), other, dc_pole }
    }

    /// Where a unison voice at `place` in its stack (−1..1) reads `table`:
    /// the shared frames, or its own when the stack is spread.
    #[inline]
    fn frames_for(&self, table: &Wavetable, shared: Frames, place: f32) -> Frames {
        let Place { position, spread } = self.place;
        if spread.is_none() {
            shared
        } else {
            Frames::at(table, position + spread.scale * place + spread.shift)
        }
    }
}

/// One sample of an oscillator: the stereo pair, and the stack's mono sum
/// before its level and pan, which is what the other oscillator hears.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    pub left: f32,
    pub right: f32,
    pub mono: f32,
}

impl Osc {
    /// A note begins: each unison voice at `phase` (0..1) plus up to
    /// `randomness` of a cycle drawn for it under `seed` — deterministic, so
    /// a render repeats — and nothing left in the halfband.
    pub fn start(&mut self, phase: f64, randomness: f64, seed: u64) {
        for (u, slot) in self.phases.iter_mut().enumerate() {
            let draw = 0.5 + 0.5 * white_noise(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) ^ u as u64);
            *slot = ((phase + randomness * draw).rem_euclid(1.0) * CYCLE) as u32;
        }
        self.clear_halfband();
    }

    /// Nothing left in the halfband or the DC blockers: what oversampling
    /// switched on, or a warp changed, under a note starts from — the
    /// memory of the last time they ran would come out as a burst.
    pub fn clear_halfband(&mut self) {
        self.decimators.iter_mut().for_each(Decimator::clear);
        self.blockers.iter_mut().for_each(DcBlock::reset);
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

    /// One sample of the stack, `oversampled` or not. The mono sum is
    /// brought down and blocked only when the other oscillator is
    /// `listening`; otherwise it is left as it was made.
    #[inline]
    pub fn sample(&mut self, r: &Reading<'_>, stack: &Stack, oversampled: bool, listening: bool) -> Sample {
        let plain = r.shaping.is_plain();
        let once = |osc: &mut Self| if plain { osc.stack::<false>(r, stack) } else { osc.stack::<true>(r, stack) };
        let out = if oversampled {
            let (first, second) = (once(self), once(self));
            let [left, right, mono] = &mut self.decimators;
            let down = |d: &mut Decimator, a: f32, b: f32| d.downsample(f64::from(a), f64::from(b)) as f32;
            Sample {
                left: down(left, first.left, second.left),
                right: down(right, first.right, second.right),
                mono: if listening { down(mono, first.mono, second.mono) } else { second.mono },
            }
        } else {
            once(self)
        };
        if plain {
            return out;
        }
        let [left, right, mono] = &mut self.blockers;
        let block = |b: &mut DcBlock, x: f32| b.tick(f64::from(x), r.dc_pole) as f32;
        let heard = if listening { block(mono, out.mono) } else { out.mono };
        Sample { left: block(left, out.left), right: block(right, out.right), mono: heard }
    }

    /// One sample of every unison voice at the stack's own rate. `WARPED`
    /// reads through the warp; the plain read is the table at the phase.
    #[inline]
    fn stack<const WARPED: bool>(&mut self, r: &Reading<'_>, stack: &Stack) -> Sample {
        let (mut l, mut rr, mut m) = (0.0f32, 0.0f32, 0.0f32);
        for u in 0..stack.count {
            let place = stack.places[u];
            let mut y = self.voice::<WARPED>(u, r.now, r.frames_for(r.now.table, r.frames, place), r);
            if let Some((old, old_frames, share)) = r.before {
                let o = self.voice::<WARPED>(u, old, r.frames_for(old.table, old_frames, place), r);
                y = y + (o - y) * share;
            }
            self.step(u);
            l += y * stack.left[u];
            rr += y * stack.right[u];
            m += y;
        }
        Sample { left: l, right: rr, mono: m / stack.count.max(1) as f32 }
    }

    /// Unison voice `u`'s read of `src`.
    #[inline]
    fn voice<const WARPED: bool>(&self, u: usize, src: Source<'_>, frames: Frames, r: &Reading<'_>) -> f32 {
        if !WARPED {
            return read(src.table, src.lanes, frames, self.phases[u]);
        }
        let s = &r.shaping;
        let t = f64::from(self.phases[u]) / CYCLE;
        let dt = f64::from(self.steps[u]) / CYCLE;
        let mut y = src.at(frames, s.read(t, r.other));
        if let Some((phase, share)) = s.mirrored(t) {
            let back = src.table_at(frames, phase);
            y += (back - y) * share;
        }
        // Each jump the warp makes, softened where the phase is within a
        // sample of it: its height is the table either side, and the corner
        // it leaves is the table's slope either side.
        for edge in r.edges.iter().flatten() {
            let since = (t - edge.at).rem_euclid(1.0);
            if since < dt || since > 1.0 - dt {
                let height = src.at(frames, edge.after) - src.at(frames, edge.before);
                let corner = (src.slope(frames, edge.after) - src.slope(frames, edge.before)) * dt;
                y += 0.5 * height * poly_blep(since, dt) + corner * poly_blamp(since, dt);
            }
        }
        (y * s.product(r.other)) as f32
    }

    #[inline]
    fn step(&mut self, u: usize) {
        self.phases[u] = self.phases[u].wrapping_add(self.steps[u]);
        self.steps[u] = self.steps[u].wrapping_add_signed(self.slides[u]);
    }
}
