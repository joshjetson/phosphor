//! The factory tables: each one a recipe of ours, worked out the first time
//! a track asks for it and kept for the rest of the run.
//!
//! Nothing here is taken from another synth. Every table is a formula —
//! written as harmonics where the shape has a clean series, drawn in time
//! where it is a process (a fold, a reset) — so the whole set is a few
//! hundred lines rather than megabytes, and the same on every machine.
//!
//! A table's name and its place in the list are stable forever: a song
//! stores the place, and the test that pins the names fails before a
//! renamed or reordered table can open an old song on the wrong sound.

use std::f64::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

use phosphor_plugin::wavetable::{Wavetable, HARMONICS};
use rustfft::num_complex::Complex;

use super::build::{from_cycles, from_harmonics, Harmonics, DRAWN, SILENCE};

/// One factory table: its name, how many frames it has (known without
/// building it, so a panel can read a position as a frame), and how to
/// make it with that many.
struct Recipe {
    name: &'static str,
    frames: usize,
    make: fn(&str, usize) -> Wavetable,
}

const RECIPES: [Recipe; 8] = [
    Recipe { name: "Basic Shapes", frames: 4, make: basic_shapes },
    Recipe { name: "Sine to Saw", frames: 64, make: sine_to_saw },
    Recipe { name: "Saw Square", frames: 32, make: saw_to_square },
    Recipe { name: "Pulse Narrow", frames: 64, make: pulse_narrow },
    Recipe { name: "Sine Fold", frames: 32, make: sine_fold },
    Recipe { name: "Drawbars", frames: 16, make: drawbars },
    Recipe { name: "Hollow Sweep", frames: 32, make: hollow_sweep },
    Recipe { name: "Resonance", frames: 64, make: resonance },
];

/// How many factory tables there are.
pub const COUNT: usize = RECIPES.len();

/// The factory tables' names, in their stable order.
pub const NAMES: [&str; COUNT] = {
    let mut names = [""; COUNT];
    let mut i = 0;
    while i < COUNT {
        names[i] = RECIPES[i].name;
        i += 1;
    }
    names
};

/// The place of the factory table called `name`, worked out where the
/// crate is compiled: a patch that names a table that is not there does not
/// build.
#[must_use]
pub const fn index_of(name: &str) -> usize {
    let mut i = 0;
    while i < COUNT {
        if same(NAMES[i].as_bytes(), name.as_bytes()) {
            return i;
        }
        i += 1;
    }
    panic!("no factory table has that name")
}

const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// How many frames each factory table has.
pub const FRAMES: [usize; COUNT] = {
    let mut frames = [0; COUNT];
    let mut i = 0;
    while i < COUNT {
        frames[i] = RECIPES[i].frames;
        i += 1;
    }
    frames
};

/// The frame of "Basic Shapes" that is the saw, where a new oscillator
/// parks its position.
pub const BASIC_SAW_FRAME: usize = 2;

/// Factory table `index` (clamped to the list), built the first time it is
/// asked for and shared after.
///
/// Builds on the calling thread, so never call it from the audio thread:
/// instruments are made on the interface thread, and a table a track
/// changes to is delivered to it built.
#[must_use]
pub fn table(index: usize) -> Arc<Wavetable> {
    static BUILT: [OnceLock<Arc<Wavetable>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let index = index.min(COUNT - 1);
    let recipe = &RECIPES[index];
    BUILT[index].get_or_init(|| Arc::new((recipe.make)(recipe.name, recipe.frames))).clone()
}

// ── Series ──

/// A sine at harmonic `n` with amplitude `amp`.
fn sine(amp: f64) -> Complex<f64> {
    Complex::new(0.0, -amp)
}

/// A falling saw: every harmonic, `2/(πn)` — falling, so its odd harmonics
/// share their sign with the square's and a blend of the two never
/// cancels.
fn saw(n: usize) -> Complex<f64> {
    sine(2.0 / (PI * n as f64))
}

/// A square: the odd harmonics, `4/(πn)`.
fn square(n: usize) -> Complex<f64> {
    if n.is_multiple_of(2) { Complex::new(0.0, 0.0) } else { sine(4.0 / (PI * n as f64)) }
}

/// A triangle: the odd harmonics at `8/(π²n²)`, alternating in sign.
fn triangle(n: usize) -> Complex<f64> {
    if n.is_multiple_of(2) {
        return Complex::new(0.0, 0.0);
    }
    let sign = if (n / 2).is_multiple_of(2) { 1.0 } else { -1.0 };
    sine(sign * 8.0 / (PI * PI * (n * n) as f64))
}

/// A pulse high for `width` of the cycle.
fn pulse(n: usize, width: f64) -> Complex<f64> {
    let k = 2.0 / (PI * n as f64);
    let turn = TAU * n as f64 * width;
    Complex::new(k * turn.sin(), -k * (1.0 - turn.cos()))
}

/// A frame from a series: harmonic `n`'s amplitude is `series(n)`.
fn series(series: impl Fn(usize) -> Complex<f64>) -> Harmonics {
    let mut h = SILENCE;
    for (n, slot) in h.iter_mut().enumerate().skip(1) {
        *slot = series(n);
    }
    h
}

/// Where each of `count` frames sits across a sweep, 0 at the first to 1
/// at the last.
fn across(count: usize) -> impl Iterator<Item = f64> {
    (0..count).map(move |f| f as f64 / (count - 1).max(1) as f64)
}

/// `count` frames, each made from where it sits across the sweep.
fn sweep(count: usize, frame: impl Fn(f64) -> Harmonics) -> Vec<Harmonics> {
    across(count).map(frame).collect()
}

/// `count` frames drawn in time: point `φ` (0..1) of the frame at `t`
/// across the sweep is `draw(t, φ)`, drawn at [`DRAWN`] points a cycle.
fn drawn(name: &str, count: usize, draw: impl Fn(f64, f64) -> f64) -> Wavetable {
    let points: Vec<f64> =
        across(count).flat_map(|t| (0..DRAWN).map(move |i| (t, i as f64 / DRAWN as f64))).map(|(t, phase)| draw(t, phase)).collect();
    from_cycles(name, &points, DRAWN, true)
}

// ── The recipes ──
//
// Each is handed the frame count its entry in `RECIPES` gives, so the count
// is written once; a recipe with a fixed list of frames is held to it by
// the test that builds every table.

/// Sine, triangle, saw, square: the four shapes every synth starts from.
fn basic_shapes(name: &str, _count: usize) -> Wavetable {
    let frames = [series(|n| if n == 1 { sine(1.0) } else { Complex::new(0.0, 0.0) }), series(triangle), series(saw), series(square)];
    from_harmonics(name, &frames, true)
}

/// From a sine to a full saw, one harmonic arriving after another, spaced
/// evenly in octaves so the sweep brightens at an even rate to the ear.
fn sine_to_saw(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = (HARMONICS as f64).powf(t);
        series(|n| saw(n) * (reach - n as f64 + 1.0).clamp(0.0, 1.0))
    });
    from_harmonics(name, &frames, true)
}

/// From a saw to a square as the even harmonics fade out.
fn saw_to_square(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| series(|n| saw(n) * (1.0 - t) + square(n) * t));
    from_harmonics(name, &frames, true)
}

/// A square narrowing to a thin pulse: width 50 % down to 2 %.
fn pulse_narrow(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let width = 0.5 - 0.48 * t;
        series(|n| pulse(n, width))
    });
    from_harmonics(name, &frames, true)
}

/// A sine driven through a sine-shaped folder, the drive rising from a
/// plain sine to eight folds.
fn sine_fold(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let drive = 1.0 + 7.0 * t;
        (PI / 2.0 * drive * (TAU * phase).sin()).sin()
    })
}

/// An organ's drawbars pulled one after another: sixteen registrations of
/// the first eight harmonics, from the fundamental alone to all out.
fn drawbars(name: &str, _count: usize) -> Wavetable {
    // Each row is a registration, harmonics 1 to 8, each 0 (in) to 8 (out).
    const SETS: [[u8; 8]; 16] = [
        [8, 0, 0, 0, 0, 0, 0, 0],
        [8, 8, 0, 0, 0, 0, 0, 0],
        [8, 8, 8, 0, 0, 0, 0, 0],
        [8, 6, 8, 4, 0, 0, 0, 0],
        [8, 8, 8, 8, 0, 0, 0, 0],
        [8, 0, 8, 0, 6, 0, 0, 0],
        [8, 4, 8, 0, 6, 0, 4, 0],
        [8, 8, 8, 6, 4, 0, 0, 0],
        [8, 8, 6, 8, 0, 6, 0, 0],
        [8, 6, 8, 6, 8, 6, 0, 0],
        [8, 8, 8, 8, 6, 6, 4, 4],
        [6, 8, 8, 6, 8, 4, 6, 4],
        [8, 8, 8, 8, 8, 6, 6, 6],
        [8, 4, 8, 4, 8, 4, 8, 6],
        [8, 8, 8, 8, 8, 8, 6, 8],
        [8, 8, 8, 8, 8, 8, 8, 8],
    ];
    // A drawbar's step is 3 dB, out to nothing at 0.
    let level = |bar: u8| if bar == 0 { 0.0 } else { 10f64.powf(-3.0 * f64::from(8 - bar) / 20.0) };
    let frames: Vec<Harmonics> =
        SETS.iter().map(|set| series(|n| if n <= set.len() { sine(level(set[n - 1])) } else { Complex::new(0.0, 0.0) })).collect();
    from_harmonics(name, &frames, true)
}

/// Odd harmonics only, with a bright band sweeping up through them: the
/// hollow, clarinet-like colour of a square, made to talk.
fn hollow_sweep(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let centre = 3.0 * 20f64.powf(t);
        series(|n| {
            if n.is_multiple_of(2) {
                return Complex::new(0.0, 0.0);
            }
            let distance = (n as f64 / centre).ln();
            sine((1.0 + 6.0 * (-distance * distance * 4.0).exp()) / n as f64)
        })
    });
    from_harmonics(name, &frames, true)
}

/// A resonant sweep in the way of phase-distortion synths: a cosine at
/// `r` times the note, restarted every cycle under a falling window, `r`
/// rising from 1 to 16 — the sound of a resonant filter's peak moving up,
/// with no filter.
fn resonance(name: &str, count: usize) -> Wavetable {
    drawn(name, count, |t, phase| {
        let ratio = 16f64.powf(t);
        (1.0 - phase) * (TAU * ratio * phase).cos()
    })
}
