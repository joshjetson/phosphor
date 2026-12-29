//! What one stereo filter costs, in the scenes that cost the most. Run on
//! its own in a release build, since a debug build's timing says nothing:
//!
//!     cargo test -p phosphor-dsp --release --lib filter::tests::cost -- --ignored --nocapture

use std::time::Instant;

use super::*;

/// Seconds of work per second of audio, as a share of one core.
fn share(settings: &[(usize, f32)]) -> f64 {
    let mut f = filter(settings);
    let n = 10 * FS as usize;
    let input = sine(220.0, 0.4, n);
    let start = Instant::now();
    render_at(&mut f, &input, 256, |at| playing(120.0, at), None);
    start.elapsed().as_secs_f64() / 10.0
}

#[test]
#[ignore = "timing: run alone in a release build"]
fn one_filter_costs_little() {
    let lfo = [(PARAM_LFO_AMOUNT, 3.0), (PARAM_RATE, 8.0), (PARAM_ENV_AMOUNT, 2.0)];
    let scenes: [(&str, Vec<(usize, f32)>); 4] = [
        ("open (default)", vec![]),
        ("lp24, lfo and envelope", [&lfo[..], &[(PARAM_CUTOFF, 800.0), (PARAM_RESONANCE, 60.0)]].concat()),
        ("ladder, driven, lfo + phase", [&lfo[..], &[(PARAM_TYPE, 2.0), (PARAM_DRIVE, 12.0), (PARAM_PHASE, 90.0)]].concat()),
        ("bp24 at half mix", vec![(PARAM_TYPE, 6.0), (PARAM_MIX, 50.0)]),
    ];
    for (name, settings) in scenes {
        println!("{name:>32}: {:.2}% of one core at 48 kHz", 100.0 * share(&settings));
    }
}
