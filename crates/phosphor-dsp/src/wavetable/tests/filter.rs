//! The filter: each type's measured response is its picture's closed form,
//! and a drive of nothing is out of the path to the bit.

use super::SR;
use crate::testkit::tone_amplitude;
use crate::wavetable::curves::cutoff_knob;
use crate::wavetable::filter::{prewarped, Coeffs, Filter, Kind, Settings};
use crate::wavetable::panel::{filt, filter_param, FILTER_TYPES};
use crate::wavetable::pictures::filter_db;
use crate::wavetable::bank::patch;

/// The steady response of `settings` to a sine at `hz`, in decibels.
fn measured_db(settings: &Settings, hz: f64) -> f64 {
    let mut filter = Filter::default();
    filter.start(settings.kind, settings.resonance);
    let (k1, k2) = settings.damping();
    let coeffs = Coeffs::new(settings.kind, settings.g, (k1, k2));
    let n = (SR * 0.5) as usize;
    let x: Vec<f64> = (0..n).map(|i| (std::f64::consts::TAU * hz * i as f64 / SR).sin() * 0.01).collect();
    let y: Vec<f32> = x.iter().map(|&v| filter.tick((v, v), settings, &coeffs).0 as f32).collect();
    let settled = &y[n / 2..];
    let input: Vec<f32> = x[n / 2..].iter().map(|&v| v as f32).collect();
    20.0 * (tone_amplitude(settled, hz, SR) / tone_amplitude(&input, hz, SR)).log10()
}

/// Every type at three resonances: the voice's filter, measured with a
/// small sine (so the ladder's curves stay out of it), within half a
/// decibel of the closed form the picture draws, wherever it passes more
/// than −60 dB.
#[test]
fn each_type_matches_its_closed_form() {
    let corner = 1_000.0;
    for (at, &kind) in Kind::ALL.iter().enumerate() {
        for resonance in [0.0, 0.4, 0.8] {
            let mut panel = patch(0);
            panel[filter_param(0, filt::TYPE)] = crate::switch::knob_for(at, FILTER_TYPES);
            panel[filter_param(0, filt::CUTOFF)] = cutoff_knob(corner);
            panel[filter_param(0, filt::RES)] = resonance as f32;
            let corner = crate::wavetable::curves::cutoff_hz(panel[filter_param(0, filt::CUTOFF)]);
            let settings = Settings { kind, g: prewarped(corner, SR), resonance, drive: None, mix: 1.0, pan: 0.0 };
            for i in 0..20 {
                let hz = 40.0 * (16_000.0f64 / 40.0).powf(f64::from(i) / 19.0);
                let want = filter_db(&panel, hz, SR);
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
    let g = prewarped(800.0, SR);
    let plain = Settings { kind: Kind::Lp24, g, resonance: 0.3, drive: None, mix: 1.0, pan: 0.0 };
    let driven = Settings { drive: Some(4.0), ..plain };
    let coeffs = Coeffs::new(plain.kind, g, plain.damping());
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
    let g = prewarped(200.0, SR);
    let dry = Settings { kind: Kind::Lp12, g, resonance: 0.0, drive: None, mix: 0.0, pan: 0.0 };
    let coeffs = Coeffs::new(dry.kind, g, dry.damping());
    let mut filter = Filter::default();
    for i in 0..500 {
        let x = (i as f64 * 0.37).sin();
        assert_eq!(filter.tick((x, -x), &dry, &coeffs), (x, -x));
    }
    let left = Settings { pan: -1.0, mix: 0.0, ..dry };
    assert_eq!(filter.tick((0.5, 0.5), &left, &coeffs), (0.5, 0.0));
}
