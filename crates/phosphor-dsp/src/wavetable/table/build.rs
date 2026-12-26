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

/// A table from its frames' harmonics. At most [`MAX_FRAMES`] are used.
///
/// # Panics
///
/// On no frames at all — a recipe's bug, never a player's input.
#[must_use]
pub fn from_harmonics(name: &str, frames: &[Harmonics], smooth: bool) -> Wavetable {
    let frames = &frames[..frames.len().min(MAX_FRAMES)];
    assert!(!frames.is_empty(), "a wavetable needs a frame");
    #[cfg(test)]
    BUILDS.with(|count| count.set(count.get() + 1));

    let plans = Plans::new();
    let count = frames.len();
    let mut cycles = vec![0.0f64; count * FRAME];
    let mut levels: Vec<Vec<f64>> = LEVEL_STRIDE.iter().map(|&stride| vec![0.0; stride * count]).collect();
    let mut buffer = Vec::new();
    let mut peak = 0.0f64;
    let plain = |_: usize, _: usize| 1.0;
    for (index, harmonics) in frames.iter().enumerate() {
        peak = peak.max(synthesise(harmonics, HARMONICS, &*plans.cycle, plain, &mut buffer));
        for (point, value) in cycles[index * FRAME..(index + 1) * FRAME].iter_mut().zip(&buffer) {
            *point = value.re;
        }
        for (k, out) in levels.iter_mut().enumerate() {
            let (stride, top, plan) = (LEVEL_STRIDE[k], top_harmonic(k), &*plans.levels[k]);
            // The level as it will be heard, for its peak; then as the
            // reader needs it.
            peak = peak.max(synthesise(harmonics, top, plan, plain, &mut buffer));
            synthesise(harmonics, top, plan, prepared, &mut buffer);
            write_guarded(&buffer, &mut out[index * stride..(index + 1) * stride]);
        }
    }
    let gain = if peak > 0.0 { 1.0 / peak } else { 0.0 };
    let scaled = |points: &[f64]| -> Vec<f32> { points.iter().map(|v| (v * gain) as f32).collect() };
    let pyramid: Vec<f32> = levels.iter().flat_map(|level| scaled(level)).collect();
    Wavetable::new(name, count, smooth, scaled(&cycles), pyramid).expect("the builder lays out whole tables")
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
    let forward = FftPlanner::new().plan_fft_forward(cycle_len);
    let mut buffer = Vec::with_capacity(cycle_len);
    let frames: Vec<Harmonics> = points.chunks_exact(cycle_len).map(|cycle| analyse(cycle, &*forward, &mut buffer)).collect();
    from_harmonics(name, &frames, smooth)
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
