//! Frames into a table: each frame's harmonics, worked out once, written
//! back out as its true cycle and at every octave of band limit.
//!
//! A frame arrives either as its harmonics — a factory recipe written in
//! the frequency domain, which is exact — or as one cycle of points, which
//! an FFT turns into harmonics. Either way the frame loses its DC. Its
//! cycle is one inverse FFT of every harmonic it has; each level is one
//! inverse FFT of the harmonics that level keeps, each divided by the
//! reader's response first ([`super::read::prepared`]), so what the reader
//! plays is the true band-limited cycle. Level `k` holds exactly harmonics
//! `1..=top_harmonic(k)` and nothing else.
//!
//! The whole table then takes one gain, so the loudest point of any cycle
//! or any level as it is heard is exactly one: every frame keeps its level
//! relative to the others, and a note that steps down a level loses only
//! the harmonics it had to.
//!
//! Never on the audio thread: this allocates and runs FFTs. Instruments are
//! built on the interface thread and tables are delivered to them built.

use std::sync::Arc;

use phosphor_plugin::wavetable::{
    top_harmonic, Wavetable, FRAME, GUARD, HARMONICS, LEVELS, LEVEL_LEN, LEVEL_STRIDE, MAX_FRAMES,
};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use super::read::prepared;

/// One frame as its harmonics: entry `n` is harmonic `n`'s complex
/// amplitude, the frame being `Σ Re(a_n · e^{2πinφ})` over a cycle
/// `φ ∈ [0, 1)`. Entry 0 (DC) is ignored. A sine at harmonic `n` is `−i`,
/// a cosine `1`.
pub type Harmonics = [Complex<f64>; HARMONICS + 1];

/// No harmonics at all: where a recipe starts (a copy of it).
pub static SILENCE: Harmonics = [Complex { re: 0.0, im: 0.0 }; HARMONICS + 1];

/// Points a frame is drawn at by a recipe that draws in time: eight times
/// a frame, so the corners of a fold or a reset are smooth enough that what
/// lies past the frame's top harmonic is already tiny when it is cut away.
pub const DRAWN: usize = FRAME * 8;

#[cfg(test)]
thread_local! {
    /// How many tables this thread has built: what the test that proves
    /// the audio path never builds one counts.
    pub(crate) static BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The inverse FFTs a build runs: one a frame's length, one each level's.
struct Plans {
    cycle: Arc<dyn Fft<f64>>,
    levels: [Arc<dyn Fft<f64>>; LEVELS],
}

impl Plans {
    fn new() -> Self {
        let mut planner = FftPlanner::new();
        Self {
            cycle: planner.plan_fft_inverse(FRAME),
            levels: std::array::from_fn(|k| planner.plan_fft_inverse(LEVEL_LEN[k])),
        }
    }
}

/// One frame worked out and not yet levelled: its cycle, each level's
/// guarded run, and its loudest point as heard. All the FFTs a table needs
/// are a frame's own, so an editor that changes one frame works out only
/// that one again and [`assemble`]s the table — the same table, to the
/// bit, a whole build would make.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    cycle: Vec<f64>,
    levels: Vec<Vec<f64>>,
    peak: f64,
}

/// What working out frames needs, planned once: the inverse FFTs, and a
/// planner for the forward one a cycle of any length is analysed with
/// (it keeps each length's plan).
pub struct Builder {
    plans: Plans,
    planner: FftPlanner<f64>,
    buffer: Vec<Complex<f64>>,
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    #[must_use]
    pub fn new() -> Self {
        Self { plans: Plans::new(), planner: FftPlanner::new(), buffer: Vec::new() }
    }

    /// A frame from its harmonics.
    pub fn frame(&mut self, harmonics: &Harmonics) -> Frame {
        let plain = |_: usize, _: usize| 1.0;
        let buffer = &mut self.buffer;
        let mut peak = synthesise(harmonics, HARMONICS, &*self.plans.cycle, plain, buffer);
        let cycle = buffer.iter().map(|v| v.re).collect();
        let levels = (0..LEVELS)
            .map(|k| {
                let (top, plan) = (top_harmonic(k), &*self.plans.levels[k]);
                // The level as it will be heard, for its peak; then as the
                // reader needs it.
                peak = peak.max(synthesise(harmonics, top, plan, plain, buffer));
                synthesise(harmonics, top, plan, prepared, buffer);
                let mut run = vec![0.0; LEVEL_STRIDE[k]];
                write_guarded(buffer, &mut run);
                run
            })
            .collect();
        Frame { cycle, levels, peak }
    }

    /// A frame from one cycle of points, any length of two or more — as
    /// [`from_cycles`] makes each.
    pub fn frame_of_cycle(&mut self, cycle: &[f64]) -> Frame {
        let forward = self.planner.plan_fft_forward(cycle.len());
        let harmonics = analyse(cycle, &*forward, &mut self.buffer);
        self.frame(&harmonics)
    }
}

/// Worked-out frames as a table, under the one gain that brings the
/// loudest point of any cycle or level as it is heard to exactly one. At
/// most [`MAX_FRAMES`] are used. Its cost is a multiply and a copy a point
/// — no FFT — so it can follow every stroke of an editor.
///
/// # Panics
///
/// On no frames at all — a recipe's bug, never a player's input.
#[must_use]
pub fn assemble(name: &str, frames: &[Frame], smooth: bool) -> Wavetable {
    let frames = &frames[..frames.len().min(MAX_FRAMES)];
    assert!(!frames.is_empty(), "a wavetable needs a frame");
    let peak = frames.iter().fold(0.0f64, |m, f| m.max(f.peak));
    let gain = if peak > 0.0 { 1.0 / peak } else { 0.0 };
    let scaled = |v: &f64| (v * gain) as f32;
    // Sized first and filled a run at a time: a chain of iterators knows
    // no length and would grow the vectors many times over.
    let mut cycles = Vec::with_capacity(frames.len() * FRAME);
    for f in frames {
        cycles.extend(f.cycle.iter().map(scaled));
    }
    let mut pyramid = Vec::with_capacity(frames.len() * LEVEL_STRIDE.iter().sum::<usize>());
    for k in 0..LEVELS {
        for f in frames {
            pyramid.extend(f.levels[k].iter().map(scaled));
        }
    }
    Wavetable::new(name, frames.len(), smooth, cycles, pyramid).expect("the builder lays out whole tables")
}

/// A table from its frames' harmonics. At most [`MAX_FRAMES`] are used.
///
/// # Panics
///
/// On no frames at all — a recipe's bug, never a player's input.
#[must_use]
pub fn from_harmonics(name: &str, frames: &[Harmonics], smooth: bool) -> Wavetable {
    #[cfg(test)]
    BUILDS.with(|count| count.set(count.get() + 1));
    let mut builder = Builder::new();
    let frames: Vec<Frame> = frames.iter().take(MAX_FRAMES).map(|h| builder.frame(h)).collect();
    assemble(name, &frames, smooth)
}

/// A table from cycles of points: each `cycle_len` points one frame, any
/// length of two or more. A cycle longer than [`FRAME`] — a recipe drawn
/// finely so its corners do not fold inside the table — keeps only the
/// harmonics a frame carries.
///
/// # Panics
///
/// When the points are not whole cycles, or there are none.
#[must_use]
pub fn from_cycles(name: &str, points: &[f64], cycle_len: usize, smooth: bool) -> Wavetable {
    assert!(cycle_len >= 2 && !points.is_empty() && points.len().is_multiple_of(cycle_len), "not whole cycles");
    #[cfg(test)]
    BUILDS.with(|count| count.set(count.get() + 1));
    let mut builder = Builder::new();
    let frames: Vec<Frame> = points.chunks_exact(cycle_len).take(MAX_FRAMES).map(|cycle| builder.frame_of_cycle(cycle)).collect();
    assemble(name, &frames, smooth)
}

/// The harmonics of one cycle, by one forward FFT of its length.
fn analyse(cycle: &[f64], forward: &dyn Fft<f64>, buffer: &mut Vec<Complex<f64>>) -> Harmonics {
    let len = cycle.len();
    buffer.clear();
    buffer.extend(cycle.iter().map(|&v| Complex::new(v, 0.0)));
    forward.process(buffer);
    let mut harmonics = SILENCE;
    for (n, slot) in harmonics.iter_mut().enumerate().skip(1).take_while(|(n, _)| 2 * n <= len) {
        // A bin's amplitude is shared with its mirror image, except at the
        // middle bin, which is its own.
        let share = if 2 * n == len { 1.0 } else { 2.0 };
        *slot = buffer[n] * (share / len as f64);
    }
    harmonics
}

/// One cycle at the plan's length into `buffer`, from the harmonics up to
/// `top`, each weighed by `weight(n, length)`; answers its peak. The
/// inverse FFT is unnormalised — each bin comes out at its own amplitude —
/// so a harmonic is split evenly between its bin and its mirror.
fn synthesise(
    harmonics: &Harmonics,
    top: usize,
    inverse: &dyn Fft<f64>,
    weight: impl Fn(usize, usize) -> f64,
    buffer: &mut Vec<Complex<f64>>,
) -> f64 {
    let len = inverse.len();
    buffer.clear();
    buffer.resize(len, Complex::new(0.0, 0.0));
    for (n, &a) in harmonics.iter().enumerate().take(top + 1).skip(1).take_while(|(n, _)| 2 * n <= len) {
        let a = a * weight(n, len);
        if 2 * n == len {
            // The middle bin is its own mirror and carries only the cosine.
            buffer[n] = Complex::new(a.re, 0.0);
        } else {
            buffer[n] = a / 2.0;
            buffer[len - n] = a.conj() / 2.0;
        }
    }
    inverse.process(buffer);
    buffer.iter().fold(0.0, |m, v| m.max(v.re.abs()))
}

/// One level's cycle into its stored run: the cycle's last point, the
/// cycle, then its first two points again (see [`GUARD`]).
fn write_guarded(buffer: &[Complex<f64>], out: &mut [f64]) {
    let len = buffer.len();
    debug_assert_eq!(out.len(), len + GUARD);
    let wrapped = std::iter::once(len - 1).chain(0..len).chain([0, 1]);
    for (point, source) in out.iter_mut().zip(wrapped) {
        *point = buffer[source].re;
    }
}

/// One cycle of a frame's harmonics up to `top` at `len` points, summed
/// directly — the slow, obvious way, which the tests hold the FFT's against.
#[cfg(test)]
pub(crate) fn additive(harmonics: &Harmonics, top: usize, len: usize) -> Vec<f64> {
    (0..len).map(|t| additive_at(harmonics, top, t as f64 / len as f64)).collect()
}

/// The same at one phase, 0..1.
#[cfg(test)]
pub(crate) fn additive_at(harmonics: &Harmonics, top: usize, phase: f64) -> f64 {
    (1..=top.min(HARMONICS))
        .map(|n| {
            let turn = std::f64::consts::TAU * n as f64 * phase;
            harmonics[n].re * turn.cos() - harmonics[n].im * turn.sin()
        })
        .sum()
}
