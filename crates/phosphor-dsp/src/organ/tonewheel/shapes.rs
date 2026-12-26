//! The two shapes a tonewheel's signal takes, as one cycle each, read with
//! linear interpolation.
//!
//! The manual wheels are cut to be "as nearly a sine wave as possible", and
//! from wheel 44 up a tuned filter on each one suppresses what harmonics are
//! left (service manual), so they are sines here. The twelve wheels only the
//! pedals use are round with two flats — the patent's "complex" wheel — and
//! give the fundamental with its odd harmonics at 1/3, 1/5, 1/7 … of it,
//! nearly a square (US patent 2,508,514, quoted on HammondWiki's
//! ComplexToneWheels page).

use std::f64::consts::TAU;

/// Points in one cycle. With linear interpolation the worst error on a sine
/// is π²/(2·2048²) of full scale, about −118 dB: far under anything the
/// organ's own leakage puts there.
pub(crate) const POINTS: usize = 2048;

/// The complex wheel's harmonics, odd, up to the fifteenth. The highest
/// complex wheel is wheel 12, 61.7 Hz, so its fifteenth is 926 Hz: under
/// Nyquist at any rate the engine runs, and one table serves every wheel.
const COMPLEX_TOP_HARMONIC: u32 = 15;

/// One cycle, with the first point repeated at the end so a read at the
/// last point interpolates toward it without a wrap.
pub(crate) type Cycle = [f32; POINTS + 1];

fn cycle(shape: impl Fn(f64) -> f64) -> Box<Cycle> {
    let mut table = Box::new([0.0; POINTS + 1]);
    for (i, point) in table.iter_mut().enumerate() {
        *point = shape(TAU * i as f64 / POINTS as f64) as f32;
    }
    table
}

/// A sine, peak 1.
pub(crate) fn sine() -> Box<Cycle> {
    cycle(f64::sin)
}

/// The complex wheel: its fundamental at the sine's level, peak 1, and its
/// odd harmonics falling as 1/n.
pub(crate) fn complex() -> Box<Cycle> {
    cycle(|x| (1..=COMPLEX_TOP_HARMONIC).step_by(2).map(|n| (f64::from(n) * x).sin() / f64::from(n)).sum())
}

/// The table's value at `phase`, in turns, 0 ≤ phase < 1.
#[inline]
pub(crate) fn read(table: &Cycle, phase: f64) -> f32 {
    let x = phase * POINTS as f64;
    let i = x as usize;
    let fraction = (x - i as f64) as f32;
    let (a, b) = (table[i], table[i + 1]);
    a + fraction * (b - a)
}
