//! Test 16: what one stereo processor costs, in the scenes that cost the
//! most. Run on its own in a release build, since a debug build's timing
//! says nothing:
//!
//!     cargo test -p phosphor-dsp --release --lib time_processor::tests::cpu -- --ignored --nocapture

use std::time::Instant;

use super::super::*;
use super::stereo::processor;
use super::*;

const HOST: f64 = 48_000.0;
const BLOCK: usize = 256;

/// Seconds of audio per second of work, as a share of one core, for a scene.
fn share(settings: &[(usize, f32)]) -> f64 {
    let mut tp = processor(HOST, settings);
    let n = 10 * HOST as usize;
    let input: Vec<f32> = (0..n).map(|i| (0.4 * (TAU * 220.0 * i as f64 / HOST).sin()) as f32).collect();
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let transport = phosphor_plugin::TransportInfo::default();
    let start = Instant::now();
    for chunk in input.chunks(BLOCK) {
        left[..chunk.len()].copy_from_slice(chunk);
        right[..chunk.len()].copy_from_slice(chunk);
        tp.process(&mut left[..chunk.len()], &mut right[..chunk.len()], &transport);
    }
    start.elapsed().as_secs_f64() / 10.0
}

/// **Test 16.** The default chorus, the shortest delays (the smooth read),
/// the longest (a tick a sample or less), the worst case — both lines
/// swept by a fast square across the handover at full depth with full
/// feedback — and a processor resting on silence.
#[test]
#[ignore = "timing: run alone in a release build"]
fn one_processor_costs_little() {
    let scenes: [(&str, Vec<(usize, f32)>); 5] = [
        ("chorus (default)", vec![]),
        ("0.5 ms, smooth read", vec![(PARAM_DELAY_A, 0.5), (PARAM_DELAY_B, 0.6), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0)]),
        ("50 ms, tick by tick", vec![(PARAM_DELAY_A, 50.0), (PARAM_DELAY_B, 45.0), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0)]),
        (
            "worst: square 20 Hz across the handover, fb 100",
            vec![(PARAM_DELAY_A, 5.3), (PARAM_DELAY_B, 5.3), (PARAM_DEPTH_A, 100.0), (PARAM_DEPTH_B, 100.0), (PARAM_WAVE, 2.0), (PARAM_RATE, 20.0), (PARAM_FEEDBACK, 100.0)],
        ),
        ("resting (silence)", vec![]),
    ];
    for (name, settings) in scenes {
        let cost = if name.starts_with("resting") {
            let mut tp = processor(HOST, &settings);
            let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
            let start = Instant::now();
            for _ in 0..(10.0 * HOST) as usize / BLOCK {
                tp.process(&mut l, &mut r, &phosphor_plugin::TransportInfo::default());
            }
            start.elapsed().as_secs_f64() / 10.0
        } else {
            share(&settings)
        };
        println!("{name:>48}: {:.2}% of one core at 48 kHz", 100.0 * cost);
    }
}
