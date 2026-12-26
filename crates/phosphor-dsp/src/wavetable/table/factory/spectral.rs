//! Tables designed as spectra: a notch walking through a saw, a comb
//! sweeping, the slope of a spectrum tilting, odd harmonics giving way to
//! even, a saw blurring into a seeded spectrum, a piano's stretched
//! partials folded onto the series, a band of harmonics moving up, and
//! glassy sparse partials.

use std::f64::consts::TAU;

use phosphor_plugin::wavetable::{Wavetable, HARMONICS};

use super::{at_phase, bump, hash2, saw, series, sine, sweep, NOTHING};
use crate::wavetable::table::build::{from_harmonics, Harmonics, SILENCE};

/// A saw with a notch moving up through it, from the second harmonic to
/// the sixty-fourth, evenly in octaves.
pub(super) fn notch_walk(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let centre = 2.0 * 32f64.powf(t);
        series(|n| saw(n) * (1.0 - 0.97 * bump(n, centre, 0.35)))
    });
    from_harmonics(name, &frames, true)
}

/// A saw through a comb whose teeth spread from every second harmonic to
/// every sixteenth: the hollow sweep of a flanger, frozen.
pub(super) fn comb_sweep(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let spacing = 2.0 + 14.0 * t;
        series(|n| saw(n) * (0.5 + 0.5 * (TAU * n as f64 / spacing).cos()))
    });
    from_harmonics(name, &frames, true)
}

/// Every harmonic, its level falling as `1/nᵖ`, the slope easing from
/// steep and dark (2) to bright (0.6, a little brighter than a saw). The
/// phases are seeded, scattered: a thousand harmonics in step would stack
/// into one spike, the table would be brought to one level by that spike,
/// and its dark frames would play forty decibels down. (A quadratic phase
/// law spreads the whole series but not its first few dozen harmonics —
/// all a band-limited level keeps at the top of the keyboard — which still
/// stack.) It stops at 0.6 for the same reason: flatter, the bright end's
/// energy alone would set the table's level.
pub(super) fn tilt(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let slope = 2.0 - 1.4 * t;
        series(|n| at_phase(1.0 / (n as f64).powf(slope), if n == 1 { 0.75 } else { hash2(53, n as u64) }))
    });
    from_harmonics(name, &frames, true)
}

/// The odd harmonics fading as the even ones rise, the note held: from a
/// square's hollow to an octave-up brightness.
pub(super) fn odd_to_even(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        series(|n| match n {
            1 => saw(1),
            _ if n.is_multiple_of(2) => saw(n) * t,
            _ => saw(n) * (1.0 - t),
        })
    });
    from_harmonics(name, &frames, true)
}

/// A saw blurring into a seeded spectrum of the same slope with phases all
/// its own: from a clean edge to a smear.
pub(super) fn blur(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        series(|n| {
            let smear = at_phase((0.3 + 0.7 * hash2(7, n as u64)) * 2.0 / (std::f64::consts::PI * n as f64), hash2(8, n as u64));
            saw(n) * (1.0 - t) + smear * t
        })
    });
    from_harmonics(name, &frames, true)
}

/// A string's partials stretched as a stiff string stretches them — the
/// k-th at `k·√(1 + B·k²)` — each folded onto the nearest harmonic, the
/// stiffness `B` rising from none: a saw that grows metallic.
pub(super) fn stretch(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let stiffness = 0.004 * t;
        let mut h: Harmonics = SILENCE;
        for k in 1..=HARMONICS {
            let at = (k as f64 * (1.0 + stiffness * (k * k) as f64).sqrt()).round() as usize;
            if at > HARMONICS {
                break;
            }
            h[at] += saw(k);
        }
        h
    });
    from_harmonics(name, &frames, true)
}

/// The note under a narrow band of harmonics that climbs from the third to
/// the forty-eighth.
pub(super) fn cluster(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let centre = 3.0 * 16f64.powf(t);
        series(|n| if n == 1 { sine(0.6) } else { sine(bump(n, centre, 0.15) / (n as f64).sqrt()) })
    });
    from_harmonics(name, &frames, true)
}

/// Sparse partials — the 1st, 5th, 9th, every fourth — brightening as more
/// of them ring: the sheen of struck glass.
pub(super) fn glass(name: &str, count: usize) -> Wavetable {
    let frames = sweep(count, |t| {
        let reach = 4.0 + 60.0 * t;
        series(|n| if n % 4 == 1 { sine((-(n as f64) / reach).exp() / (n as f64).sqrt()) } else { NOTHING })
    });
    from_harmonics(name, &frames, true)
}
