//! The envelope generator, as the VCF's IL-AL-A-D-R and the VCA's ADSR.

use super::super::env::{Env, Levels, Rates};
use super::*;

const IL_AL: Levels = Levels { start: -3.0, peak: 2.0, rest: 0.0 };

/// The level after `steps` steps, the key held `held` steps.
fn run(levels: &Levels, rates: &Rates, held: usize, steps: usize) -> Vec<f64> {
    let mut env = Env::new();
    let mut out = Vec::with_capacity(steps);
    for step in 0..steps {
        if step == 0 {
            env.gate_on();
        }
        if step == held {
            env.gate_off();
        }
        out.push(env.tick(levels, rates, None));
    }
    out
}

/// IL-AL: from IL, up to AL in the attack time, down to rest in the decay
/// time, held, back to IL in the release time.
#[test]
fn the_filter_envelope_runs_il_al_rest_il() {
    // A 100-step attack, 200-step decay, 300-step release.
    let rates = Rates::new(100.0, 200.0, 300.0, 1.0);
    let out = run(&IL_AL, &rates, 1_000, 1_400);
    // One step of a hundred into the attack: barely off IL.
    assert!((out[0] - IL_AL.start).abs() < 0.1, "{}", out[0]);
    // Each segment lands within a step of its time (the last step's
    // rounding may leave it a hair short).
    assert!((out[99] - IL_AL.peak).abs() < 1e-9 && out[100] == IL_AL.peak, "the peak at the attack time");
    assert_eq!(out[301], IL_AL.rest, "the rest after the decay");
    assert_eq!(out[999], IL_AL.rest, "held at rest");
    assert_eq!(out[1_301], IL_AL.start, "back to IL after the release");
    assert!(out[1_150] < IL_AL.rest && out[1_150] > IL_AL.start);
}

/// With IL and AL both at nothing the envelope does nothing at all.
#[test]
fn nothing_at_il_and_al_means_no_sweep() {
    let flat = Levels { start: 0.0, peak: 0.0, rest: 0.0 };
    let out = run(&flat, &Rates::new(10.0, 10.0, 10.0, 1.0), 50, 100);
    assert!(out.iter().all(|&v| v == 0.0));
}

/// The VCA's times land where the levers say, at the sample rate.
#[test]
fn the_amplifier_envelope_keeps_its_times() {
    let adsr = Levels { start: 0.0, peak: 1.0, rest: 0.5 };
    let rates = Rates::new(0.001, 0.010, 0.010, RATE);
    let out = run(&adsr, &rates, 4_800, 6_000);
    assert!(out[46] < 1.0 && out[47] == 1.0, "1 ms attack: {} {}", out[46], out[47]);
    assert_eq!(out[48 + 480], 0.5, "10 ms decay to sustain");
    assert_eq!(out[4_800 + 480], 0.0, "10 ms release to nothing");
}

/// A key struck again mid-release rises from where it had fallen to.
#[test]
fn a_restrike_rises_from_where_it_is() {
    let adsr = Levels { start: 0.0, peak: 1.0, rest: 1.0 };
    let rates = Rates::new(100.0, 100.0, 100.0, 1.0);
    let mut env = Env::new();
    env.gate_on();
    (0..200).for_each(|_| _ = env.tick(&adsr, &rates, None));
    env.gate_off();
    let fallen = (0..30).map(|_| env.tick(&adsr, &rates, None)).last().unwrap();
    env.gate_on();
    let next = env.tick(&adsr, &rates, None);
    assert!(next >= fallen && next - fallen < 0.05, "{fallen} → {next}");
}
