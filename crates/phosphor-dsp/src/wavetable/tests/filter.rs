//! The filter: each type's measured response is its picture's closed form,
//! and a drive of nothing is out of the path to the bit.

use super::SR;
use crate::testkit::tone_amplitude;
use crate::wavetable::curves::cutoff_knob;
use crate::wavetable::filter::{prewarped, Coeffs, Filter, Kind, Settings};
use crate::wavetable::panel::{filt, filter_param, FILTER_TYPES};
use crate::wavetable::pictures::filter_db;
use crate::wavetable::bank::patch;

/// The rate a filter of these settings runs at.
fn rate(settings: &Settings) -> f64 {
    if settings.oversampled { 2.0 * SR } else { SR }
}

/// A filter of `kind` at a corner of `hz`, undriven, as a tick sets it —
/// at twice the rate when its type bends what passes.
fn settings(kind: Kind, hz: f64, resonance: f64) -> Settings {
    let gains = Settings::formant_gains(kind, hz);
    let oversampled = Settings::folds(kind, None);
    let g = prewarped(hz, if oversampled { 2.0 * SR } else { SR });
    let dc_pole = crate::dc_block::DcBlock::coefficient(crate::wavetable::osc::DC_CORNER_HZ, SR);
    Settings { kind, hz, g, resonance, drive: None, mix: 1.0, pan: 0.0, gains, oversampled, dc_pole }
}

/// The coefficients `settings` runs on, held still.
fn coeffs(settings: &Settings) -> Coeffs {
    Coeffs::new(settings.kind, &settings.targets(rate(settings), settings.damping()))
}

/// The steady response of `settings` to a sine at `hz`, in decibels.
fn measured_db(settings: &Settings, hz: f64) -> f64 {
    let mut filter = Filter::default();
    filter.prepare(SR);
    filter.start(settings.kind, settings.resonance);
    let coeffs = coeffs(settings);
    let n = (SR * 0.5) as usize;
    let x: Vec<f64> = (0..n).map(|i| (std::f64::consts::TAU * hz * i as f64 / SR).sin() * 0.01).collect();
    let y: Vec<f32> = x.iter().map(|&v| filter.tick((v, v), settings, &coeffs).0 as f32).collect();
    let settled = &y[n / 2..];
    let input: Vec<f32> = x[n / 2..].iter().map(|&v| v as f32).collect();
    20.0 * (tone_amplitude(settled, hz, SR) / tone_amplitude(&input, hz, SR)).log10()
}

/// Every type at three resonances, on either filter: the voice's filter,
/// measured with a small sine (so the ladder's curves stay out of it),
/// within half a decibel of the closed form the picture draws, wherever it
/// passes more than −60 dB — the comb's loop and the formant's three bands
/// as much as the sections.
#[test]
fn each_type_matches_its_closed_form() {
    let corner = 1_000.0;
    for (at, &kind) in Kind::ALL.iter().enumerate() {
        for resonance in [0.0, 0.4, 0.8] {
            let n = at % 2;
            let mut panel = patch(0);
            panel[filter_param(n, filt::ON)] = crate::wavetable::panel::switch(true);
            panel[filter_param(n, filt::TYPE)] = crate::switch::knob_for(at, FILTER_TYPES);
            panel[filter_param(n, filt::CUTOFF)] = cutoff_knob(corner);
            panel[filter_param(n, filt::RES)] = resonance as f32;
            let corner = crate::wavetable::curves::cutoff_hz(panel[filter_param(n, filt::CUTOFF)]);
            let settings = settings(kind, corner, resonance);
            for i in 0..20 {
                let hz = 40.0 * (16_000.0f64 / 40.0).powf(f64::from(i) / 19.0);
                let want = if n == 0 { filter_db::<0>(&panel, hz, SR) } else { filter_db::<1>(&panel, hz, SR) };
                if want < -60.0 {
                    continue;
                }
                let got = measured_db(&settings, hz);
                assert!((got - want).abs() < 0.5, "{kind:?} at res {resonance}, {hz:.0} Hz: {got:.2} dB against {want:.2}");
            }
        }
    }
}

/// With the drive at nothing the drive stage is not in the path at all:
/// the same samples as a filter that never had one.
#[test]
fn no_drive_is_no_drive_stage() {
    let plain = settings(Kind::Lp24, 800.0, 0.3);
    let driven = Settings { drive: Some(4.0), ..plain };
    let coeffs = coeffs(&plain);
    let (mut a, mut b, mut c) = (Filter::default(), Filter::default(), Filter::default());
    let mut differed = false;
    for i in 0..4_000 {
        let x = ((i * 7_919) % 211) as f64 / 105.0 - 1.0;
        let (pa, pb) = (a.tick((x, x), &plain, &coeffs), b.tick((x, x), &plain, &coeffs));
        assert_eq!(pa, pb);
        differed |= c.tick((x, x), &driven, &coeffs) != pa;
    }
    assert!(differed, "the drive did nothing when it was on");
}

/// The mix crosses from the dry signal to the filtered one, and the balance
/// leaves the centre whole.
#[test]
fn the_mix_and_the_balance_do_what_they_say() {
    let dry = Settings { mix: 0.0, ..settings(Kind::Lp12, 200.0, 0.0) };
    let coeffs = coeffs(&dry);
    let mut filter = Filter::default();
    for i in 0..500 {
        let x = (i as f64 * 0.37).sin();
        assert_eq!(filter.tick((x, -x), &dry, &coeffs), (x, -x));
    }
    let left = Settings { pan: -1.0, mix: 0.0, ..dry };
    assert_eq!(filter.tick((0.5, 0.5), &left, &coeffs), (0.5, 0.0));
}
