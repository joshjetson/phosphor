//! The factory tables: each one a recipe of ours, worked out the first time
//! a track asks for it and kept for the rest of the run.
//!
//! Nothing here is taken from another synth. Every table is a formula —
//! written as harmonics where the shape has a clean series, drawn in time
//! where it is a process (a fold, a reset), worked out from a circuit's
//! response where it is a circuit (a ladder filter opening) — so the whole
//! set is a few hundred lines rather than megabytes, and the same on every
//! machine.
//!
//! A table's name and its place in the list are stable forever: a song
//! stores the place, and the test that pins the names fails before a
//! renamed or reordered table can open an old song on the wrong sound. New
//! tables go on the end.

use std::f64::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

use phosphor_plugin::wavetable::Wavetable;
use rustfft::num_complex::Complex;

use super::build::{from_cycles, Harmonics, DRAWN, SILENCE};

mod analog;
mod basic;
mod digital;
mod fm;
mod organic;
mod spectral;
mod vocal;

/// One factory table: its name, how many frames it has (known without
/// building it, so a panel can read a position as a frame), and how to
/// make it with that many.
struct Recipe {
    name: &'static str,
    frames: usize,
    make: fn(&str, usize) -> Wavetable,
}

const fn recipe(name: &'static str, frames: usize, make: fn(&str, usize) -> Wavetable) -> Recipe {
    Recipe { name, frames, make }
}

const RECIPES: [Recipe; 49] = [
    // The first eight, the shapes and the classic sweeps.
    recipe("Basic Shapes", 4, basic::basic_shapes),
    recipe("Sine to Saw", 64, basic::sine_to_saw),
    recipe("Saw Square", 32, basic::saw_to_square),
    recipe("Pulse Narrow", 64, basic::pulse_narrow),
    recipe("Sine Fold", 32, basic::sine_fold),
    recipe("Drawbars", 16, basic::drawbars),
    recipe("Hollow Sweep", 32, basic::hollow_sweep),
    recipe("Resonance", 64, basic::resonance),
    // Analog circuits.
    recipe("Ladder Saw", 64, analog::ladder_saw),
    recipe("Ladder Pulse", 64, analog::ladder_square),
    recipe("Soft Saw", 32, analog::soft_saw),
    recipe("Saw Octaves", 32, analog::saw_octaves),
    recipe("Tri to Saw", 64, analog::tri_to_saw),
    recipe("Sync Saw", 64, analog::sync_saw),
    recipe("Sync Square", 64, analog::sync_square),
    recipe("Sync Sine", 64, analog::sync_sine),
    // Digital processes.
    recipe("Bit Steps", 32, digital::bit_steps),
    recipe("Rate Steps", 32, digital::rate_steps),
    recipe("Hashed", 32, digital::hashed),
    recipe("Tanh Drive", 32, digital::tanh_drive),
    recipe("Diode", 32, digital::diode),
    recipe("PD Saw", 64, digital::pd_saw),
    recipe("PD Square", 64, digital::pd_square),
    recipe("Wrap Fold", 64, digital::wrap_fold),
    recipe("Peak Walk", 64, digital::peak_walk),
    // Voices.
    recipe("Vowels", 64, vocal::vowels),
    recipe("Vowels High", 64, vocal::vowels_high),
    recipe("Talk", 64, vocal::talk),
    // Frequency modulation.
    recipe("FM 1:1", 64, fm::fm_one),
    recipe("FM 2:1", 64, fm::fm_two),
    recipe("FM 3:1", 64, fm::fm_three),
    recipe("FM Feedback", 64, fm::fm_feedback),
    recipe("FM Two Mods", 64, fm::fm_two_mods),
    // Designed as spectra.
    recipe("Notch Walk", 64, spectral::notch_walk),
    recipe("Comb Sweep", 64, spectral::comb_sweep),
    recipe("Tilt", 32, spectral::tilt),
    recipe("Odd to Even", 32, spectral::odd_to_even),
    recipe("Blur", 32, spectral::blur),
    recipe("Stretch", 32, spectral::stretch),
    recipe("Cluster", 64, spectral::cluster),
    recipe("Glass", 32, spectral::glass),
    // Instruments and air.
    recipe("Breath", 32, organic::breath),
    recipe("Grit", 32, organic::grit),
    recipe("Reed", 32, organic::reed),
    recipe("Brass", 32, organic::brass),
    recipe("Strings", 32, organic::strings),
    recipe("Pluck Decay", 64, organic::pluck_decay),
    recipe("Bell", 32, organic::bell),
    recipe("Noise Steps", 32, organic::noise_steps),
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

/// Nothing at a harmonic.
const NOTHING: Complex<f64> = Complex::new(0.0, 0.0);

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
    if n.is_multiple_of(2) { NOTHING } else { sine(4.0 / (PI * n as f64)) }
}

/// A triangle: the odd harmonics at `8/(π²n²)`, alternating in sign.
fn triangle(n: usize) -> Complex<f64> {
    if n.is_multiple_of(2) {
        return NOTHING;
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

/// A harmonic of amplitude `amp` at phase `phase` (turns).
fn at_phase(amp: f64, phase: f64) -> Complex<f64> {
    Complex::from_polar(amp, TAU * phase)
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

/// A number in 0..1 from `seed`, the same on every machine (splitmix64):
/// what the tables that sound random are made from, so they never change.
fn hash(seed: u64) -> f64 {
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) as f64 / u64::MAX as f64
}

/// The same from two numbers — a key and a harmonic, say.
fn hash2(a: u64, b: u64) -> f64 {
    hash(a.wrapping_mul(0x1000_0000_01b3) ^ b)
}

/// A bump of height 1 at harmonic `centre`, `width` octaves wide either
/// side — how a resonance or a formant lifts the harmonics near it.
fn bump(n: usize, centre: f64, width: f64) -> f64 {
    let octaves = (n as f64 / centre).log2() / width;
    (-octaves * octaves).exp()
}
