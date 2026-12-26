//! The two filters, measured, and where the corners go.

use super::super::channel::ChannelPanel;
use super::super::filters::{Corners, Filters};
use super::super::layer::{corners, LayerTick};
use super::*;

/// Steady-state gain of a sine at `hz` through the pair set to `corners`.
fn gain_at(hz: f64, corners: &Corners) -> f64 {
    let mut filters = Filters::default();
    filters.set(corners, RATE);
    let n = 48_000;
    let mut peak = 0.0f64;
    for i in 0..n {
        let x = (std::f64::consts::TAU * hz * i as f64 / RATE).sin();
        let y = filters.tick(x);
        if i > n / 2 {
            peak = peak.max(y.abs());
        }
    }
    peak
}

fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

const OPEN_HIGH: f64 = 10.0;
const OPEN_LOW: f64 = 20_000.0;

/// Two poles each: −12 dB an octave above the low-pass's corner, +12 below
/// the high-pass's, measured an octave and two away.
#[test]
fn each_filter_falls_twelve_decibels_an_octave() {
    let low = Corners { high_hz: OPEN_HIGH, high_q: 0.5, low_hz: 500.0, low_q: 0.5 };
    let slope = db(gain_at(2_000.0, &low)) - db(gain_at(4_000.0, &low));
    assert!((slope - 12.0).abs() < 1.0, "low-pass {slope} dB an octave");
    let high = Corners { high_hz: 2_000.0, high_q: 0.5, low_hz: OPEN_LOW, low_q: 0.5 };
    let slope = db(gain_at(500.0, &high)) - db(gain_at(250.0, &high));
    assert!((slope - 12.0).abs() < 1.0, "high-pass {slope} dB an octave");
}

/// The peak rises with resonance and stays finite; at the top the filter
/// still rings down rather than oscillating.
#[test]
fn resonance_peaks_but_never_oscillates() {
    let q = |k: f64| super::super::curves::resonance_q(k);
    let at_corner = |res: f64| gain_at(1_000.0, &Corners { high_hz: OPEN_HIGH, high_q: 0.5, low_hz: 1_000.0, low_q: q(res) });
    assert!(at_corner(1.0) > at_corner(0.5) && at_corner(0.5) > at_corner(0.0));
    // The resonance takes its lift from the pass band: at the top the corner
    // stands under +6 dB, where a plain state-variable filter's would be +16.
    assert!(at_corner(1.0) < 2.0, "{}", at_corner(1.0));
    assert!(gain_at(100.0, &Corners { high_hz: OPEN_HIGH, high_q: 0.5, low_hz: 1_000.0, low_q: q(1.0) }) < 0.35);

    let mut filters = Filters::default();
    filters.set(&Corners { high_hz: 500.0, high_q: q(1.0), low_hz: 500.0, low_q: q(1.0) }, RATE);
    filters.tick(1.0);
    let tail = (0..48_000).map(|_| filters.tick(0.0).abs()).last().unwrap();
    assert!(tail < 1e-6, "{tail}");
}

/// The high-pass into the low-pass at one corner is a band-pass: the
/// corner passes, an octave either side is down.
#[test]
fn the_pair_is_a_band_pass() {
    let band = Corners { high_hz: 1_000.0, high_q: 2.0, low_hz: 1_000.0, low_q: 2.0 };
    let centre = gain_at(1_000.0, &band);
    assert!(centre > gain_at(500.0, &band) * 2.0 && centre > gain_at(2_000.0, &band) * 2.0);
}

fn layer_at(panel: &ChannelPanel, note: f64, env: f64) -> Corners {
    let at = LayerTick { note, ribbon: 1.0, octaves: 0.0, velocity: 0.0, pressure: 0.0, gain: 1.0, drift: 0.0 };
    corners(panel, note, &at, 0.0, env)
}

/// Both corners follow the key and the footage one octave an octave, and
/// the VCF envelope moves the high-pass half as far as the low-pass.
#[test]
fn the_corners_track_the_key_and_the_envelope() {
    let mut p = still();
    p[ch(0, C_HPF)] = 0.3;
    p[ch(0, C_LPF)] = 0.5;
    let panel = ChannelPanel::read(&p, 0, RATE, RATE / TICK as f64);
    let (c4, c5) = (layer_at(&panel, 60.0, 0.0), layer_at(&panel, 72.0, 0.0));
    assert!((c5.low_hz / c4.low_hz - 2.0).abs() < 1e-9);
    assert!((c5.high_hz / c4.high_hz - 2.0).abs() < 1e-9);
    assert!((c4.low_hz - super::super::curves::cutoff_hz(0.5)).abs() < 1e-9, "the lever's own corner at middle C");

    let swept = layer_at(&panel, 60.0, 2.0);
    assert!((swept.low_hz / c4.low_hz - 4.0).abs() < 1e-9, "two octaves on the low-pass");
    assert!((swept.high_hz / c4.high_hz - 2.0).abs() < 1e-9, "one on the high-pass");

    p[ch(0, C_FEET)] = crate::switch::knob_for(3, 6);
    let four = ChannelPanel::read(&p, 0, RATE, RATE / TICK as f64);
    assert!((layer_at(&four, 60.0, 0.0).low_hz / c4.low_hz - 2.0).abs() < 1e-9, "4' is an octave up");
}
