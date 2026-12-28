//! Test 6: the latency each mode declares is the latency it has.

use super::super::latency::{spectral_window, stretcher_latency};
use super::meter::onset;
use super::*;

/// The stretcher's own report agrees with the closed form the mixer plans
/// from, at every common rate.
#[test]
fn the_stretchers_latency_is_the_closed_form() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let (window, interval, split) = spectral_window(rate);
        let mut stretch = audio_stretch::Stretch::with_seed(1);
        stretch.configure(2, window, interval, split);
        assert_eq!((stretch.input_latency(), stretch.output_latency()), stretcher_latency(window, interval, split), "at {rate}");
    }
}

/// **Declared = measured, at no shift**: a click comes out exactly the
/// declared number of samples later in every mode, at every common rate —
/// the very first sample an engine is given as much as any later one.
#[test]
fn a_click_lands_at_the_declared_latency() {
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for (index, &mode) in Mode::ALL.iter().enumerate() {
            for click in [0, 1000] {
                let mut p = shifter(rate, &[(PARAM_MODE, index as f32)]);
                let late = p.latency();
                let mut x = vec![0.0f32; late + 4096];
                x[click] = 1.0;
                let y = mono(&mut p, &x, 256);
                let at = onset(&y).expect("the click came out");
                println!("{mode:?} at {rate}: declared {late}, click at +{}", at as i64 - click as i64);
                assert_eq!(at, click + late, "{mode:?} at {rate}, a click at {click}");
            }
        }
    }
}
