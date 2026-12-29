//! What one stereo saturator costs. Run on its own in a release build:
//!
//!     cargo test -p phosphor-dsp --release --lib saturator::tests::cost -- --ignored --nocapture

use std::time::Instant;

use super::*;

#[test]
#[ignore = "timing: run alone in a release build"]
fn one_saturator_costs_little() {
    let scenes: [(&str, Vec<(usize, f32)>); 4] = [
        ("tube (default)", vec![]),
        ("fold, 36 dB", vec![(PARAM_MODE, mode_index(Mode::Fold)), (PARAM_DRIVE, 36.0)]),
        ("tape, crushed 8 bits at 11 kHz", vec![(PARAM_MODE, mode_index(Mode::Tape)), (PARAM_BITS, 8.0), (PARAM_RATE, 11_025.0)]),
        ("fuzz at half mix", vec![(PARAM_MODE, mode_index(Mode::Fuzz)), (PARAM_DRIVE, 30.0), (PARAM_MIX, 50.0)]),
    ];
    let input = sine(220.0, 0.4, 10 * FS as usize);
    for (name, settings) in scenes {
        let mut s = saturator(&settings);
        let start = Instant::now();
        render(&mut s, &input, 256);
        println!("{name:>32}: {:.2}% of one core at 48 kHz", 100.0 * start.elapsed().as_secs_f64() / 10.0);
    }
}
