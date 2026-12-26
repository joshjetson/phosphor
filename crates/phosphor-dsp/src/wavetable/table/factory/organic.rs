//! Instruments and air, by their spectra: breath, grit, a reed, brass
//! opening with the player's pressure, a bowed string's body, a plucked
//! string losing its highs, a bell's partials dying at their own rates,
//! and stepped noise.

use phosphor_plugin::wavetable::Wavetable;

use super::{at_phase, bump, drawn, hash, hash2, saw, series, sine, sweep};
use crate::wavetable::table::build::from_harmonics;

/// A seeded phase for harmonic `n`: what turns a spectrum into air.
fn airy(n: usize) -> f64 {
    hash2(41, n as u64)
}

/// The note under breath: seeded phases at a gentle slope, a low-pass
/// opening from the fourth harmonic to the two hundredth.
pub(super) fn breath(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = 4.0 * 50f64.powf(t);
        series(|n| {
            let air = at_phase((-(n as f64) / reach).exp() / (n as f64).sqrt(), airy(n));
            if n == 1 { sine(0.8) + air } else { air }
        })
    });
    from_harmonics(name, &frames, true)
}

/// A saw with grit rising in its upper harmonics: their phases scattered
/// further and further from the saw's.
pub(super) fn grit(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        series(|n| {
            if n < 8 {
                return saw(n);
            }
            let scattered = at_phase(saw(n).norm(), airy(n));
            saw(n) * (1.0 - t) + scattered * t
        })
    });
    from_harmonics(name, &frames, true)
}

/// A reed: odd harmonics strong, even ones faint, brightening as it is
/// blown harder.
pub(super) fn reed(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = 3.0 + 40.0 * t;
        series(|n| {
            let weight = if n.is_multiple_of(2) { 0.15 } else { 1.0 };
            saw(n) * weight * (-(n as f64) / reach).exp()
        })
    });
    from_harmonics(name, &frames, true)
}

/// Brass: soft, nearly the note alone, opening into a blare as the
/// player's pressure rises — the more pressure, the more harmonics.
pub(super) fn brass(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = 1.0 + 25.0 * t.powf(1.5);
        series(|n| sine((-(n as f64 - 1.0) / reach).exp() / (n as f64).powf(0.3)))
    });
    from_harmonics(name, &frames, true)
}

/// A bowed string: a saw shaped by a body's three resonances, brighter as
/// the bow digs in.
pub(super) fn strings(name: &str, count: usize) -> Wavetable {
    const BODY: [(f64, f64); 3] = [(3.0, 0.8), (7.0, 0.6), (13.0, 0.5)];
    let frames = sweep(count, |t| {
        let reach = 6.0 + 80.0 * t;
        series(|n| {
            let body = 0.4 + BODY.iter().map(|&(centre, lift)| lift * bump(n, centre, 0.3)).sum::<f64>();
            saw(n) * body * (-(n as f64) / reach).exp()
        })
    });
    from_harmonics(name, &frames, true)
}

/// A plucked string over time: every harmonic there at the pluck, the
/// higher ones dying faster, down to little more than the note.
pub(super) fn pluck_decay(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| series(|n| saw(n) * (-(n as f64 - 1.0) * 0.5 * t).exp()));
    from_harmonics(name, &frames, true)
}

/// A bell: its partials (hum, prime, tierce, quint, nominal and above,
/// placed on the series an octave below the strike), each dying at its own
/// rate, the high ones first.
pub(super) fn bell(name: &str, count: usize) -> Wavetable {
    // Harmonic, level, how fast it dies.
    const PARTIALS: [(usize, f64, f64); 9] =
        [(1, 0.7, 0.5), (2, 1.0, 0.8), (3, 0.6, 1.5), (4, 0.5, 1.2), (5, 0.45, 2.0), (6, 0.35, 2.5), (8, 0.3, 3.0), (11, 0.25, 4.0), (14, 0.2, 5.0)];
    let frames = sweep(count, |t| {
        series(|n| {
            let level: f64 = PARTIALS.iter().filter(|p| p.0 == n).map(|&(_, level, rate)| level * (-rate * 3.0 * t).exp()).sum();
            sine(level)
        })
    });
    from_harmonics(name, &frames, true)
}

/// Steps a cycle in the noise-step table.
const NOISE_STEPS: usize = 16;

/// Seeded random steps, sixteen a cycle, gliding from one set to the next
/// across the table: a sample-and-hold frozen into waves.
pub(super) fn noise_steps(name: &str, count: usize) -> Wavetable {
    const SETS: f64 = 4.0;
    drawn(name, count, |t, phase| {
        let at = t * SETS;
        let (set, toward) = (at.floor().min(SETS - 1.0) as u64, at - at.floor().min(SETS - 1.0));
        let step = (phase * NOISE_STEPS as f64) as u64;
        let level = |set: u64| 2.0 * hash(set * NOISE_STEPS as u64 + step) - 1.0;
        level(set) * (1.0 - toward) + level(set + 1) * toward
    })
}
