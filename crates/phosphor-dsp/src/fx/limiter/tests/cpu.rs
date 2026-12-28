//! What one stereo limiter costs, on average and in its worst block. Run
//! on its own in a release build, since a debug build's timing says
//! nothing:
//!
//!     cargo test -p phosphor-dsp --release --lib fx::limiter::tests::cpu -- --ignored --nocapture

use std::time::Instant;

use super::*;

/// The block the worst case is measured in: a small device buffer.
const BLOCK: usize = 128;
/// Seconds of audio run through each scene.
const SECONDS: usize = 10;

/// The share of one core a scene costs at 48 kHz, on average and in its
/// worst block against the time that block lasts: the least of three runs
/// each, so a busy machine's other work does not count against it.
fn cost(style: usize, input: &[f32], switching: bool) -> (f64, f64) {
    (0..3).map(|_| run_once(style, input, switching)).fold((f64::MAX, f64::MAX), |(a, w), (b, v)| (a.min(b), w.min(v)))
}

fn run_once(style: usize, input: &[f32], switching: bool) -> (f64, f64) {
    run_with(style, input, switching, |_| {})
}

fn run_with(style: usize, input: &[f32], switching: bool, setup: impl Fn(&mut Limiter)) -> (f64, f64) {
    let mut lim = limiter(FS, style, -1.0);
    setup(&mut lim);
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let budget = BLOCK as f64 / FS;
    let mut worst = 0.0f64;
    let start = Instant::now();
    for (index, chunk) in input.chunks(BLOCK).enumerate() {
        left[..chunk.len()].copy_from_slice(chunk);
        right[..chunk.len()].copy_from_slice(chunk);
        let block = Instant::now();
        if switching && index % 94 == 0 {
            lim.set_param_natural(PARAM_STYLE, ((index / 94) % STYLES.len()) as f32);
        }
        lim.process(&mut left[..chunk.len()], &mut right[..chunk.len()]);
        worst = worst.max(block.elapsed().as_secs_f64() / budget);
    }
    (start.elapsed().as_secs_f64() / SECONDS as f64, worst)
}

/// **About a third of a percent of a core while it works, nearly nothing
/// while it idles.** A drum loop driven 10 dB into the ceiling in each
/// style, the same loop 10 dB under it (where the gate skips the
/// detector), and the style changed four times a second; average and
/// worst block, in percent of one core at 48 kHz.
#[test]
#[ignore]
fn what_it_costs() {
    let drums = drum_loop(SECONDS as f64, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let loud: Vec<f32> = drums.iter().map(|v| v / top * lin(9.0) as f32).collect();
    let quiet: Vec<f32> = drums.iter().map(|v| v / top * lin(-11.0) as f32).collect();
    for (style, named) in STYLES.iter().enumerate() {
        let (average, worst) = cost(style, &loud, false);
        println!("{:6} limiting: {:.3}% average, {:.2}% worst block", named.name, 100.0 * average, 100.0 * worst);
    }
    let (average, worst) = cost(0, &quiet, false);
    println!("idle (gated): {:.3}% average, {:.2}% worst block", 100.0 * average, 100.0 * worst);
    let (average, worst) = cost(0, &loud, true);
    println!("style changes: {:.3}% average, {:.2}% worst block", 100.0 * average, 100.0 * worst);
    let best_of = |setup: &dyn Fn(&mut Limiter)| (0..3).map(|_| run_with(0, &loud, false, setup)).fold((f64::MAX, f64::MAX), |(a, w), (b, v)| (a.min(b), w.min(v)));
    let (average, worst) = best_of(&|lim| {
        lim.set_param_natural(PARAM_CLIP, CLIP_MAX_DB);
        lim.snap();
    });
    println!("clip at 6 dB: {:.3}% average, {:.2}% worst block", 100.0 * average, 100.0 * worst);
    let (average, worst) = best_of(&|lim| lim.set_monitor(LISTEN_MATCHED | LISTEN_WATCHED));
    println!("matched listening: {:.3}% average, {:.2}% worst block", 100.0 * average, 100.0 * worst);
    let ns = cost(0, &loud, false).0 / FS * 1e9;
    println!("clean, limiting a mono loop: {ns:.0} ns a frame");
    // Two different channels: the loop against itself a third of a second
    // later, so neither the mono shortcut nor the quieter channel's skip
    // can help much.
    let late = (FS / 3.0) as usize;
    let (mut l, mut r) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let mut best = f64::MAX;
    for _ in 0..3 {
        let mut lim = limiter(FS, 0, -1.0);
        let start = Instant::now();
        for (index, chunk) in loud.chunks(BLOCK).enumerate() {
            l[..chunk.len()].copy_from_slice(chunk);
            for (i, slot) in r[..chunk.len()].iter_mut().enumerate() {
                *slot = loud[(index * BLOCK + i + late) % loud.len()];
            }
            lim.process(&mut l[..chunk.len()], &mut r[..chunk.len()]);
        }
        best = best.min(start.elapsed().as_secs_f64() / SECONDS as f64);
    }
    println!("clean, limiting a stereo loop: {:.3}% average, {:.0} ns a frame", 100.0 * best, best / FS * 1e9);
}
