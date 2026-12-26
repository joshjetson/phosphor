//! The DCO: the falling ramp, the pulse locked to it, the sub, the range.

use super::*;

#[test]
fn the_saw_falls_and_the_pulse_is_locked_to_it() {
    // A Juno-6/60 resets its ramp with a PNP on the falling edge of the
    // clock, so the sawtooth falls; the pulse is a comparator on that same
    // ramp, so its edges are the ramp's; the sub is a flip-flop on the
    // clock, so it is exactly half the frequency.
    let mut dco = JunoDco::new();
    dco.set_freq(441.0, 44100.0); // 100 samples per period
    let mut saw = Vec::new();
    let mut pulse = Vec::new();
    let mut sub = Vec::new();
    for _ in 0..400 {
        let (s, p, u) = dco.tick(0.5);
        saw.push(s);
        pulse.push(p);
        sub.push(u);
    }
    assert!(saw[20] > saw[80], "the sawtooth rises: {} then {}", saw[20], saw[80]);
    // The ramp only ever rises across a reset, and the reset is band
    // limited across two samples, so each run of rises is one reset.
    let rises: Vec<usize> = (1..400).filter(|&i| saw[i] > saw[i - 1]).collect();
    let resets: Vec<usize> =
        rises.iter().copied().filter(|i| !rises.contains(&(i - 1))).collect();
    assert_eq!(resets, [99, 199, 299, 399], "the ramp does not reset once a period");
    let pulse_rises: Vec<usize> =
        (1..400).filter(|&i| pulse[i] > 0.0 && pulse[i - 1] <= 0.0).collect();
    assert_eq!(resets, pulse_rises, "the pulse is not locked to the ramp");
    // The flip-flop toggles on the reset, so the sub's edges are the
    // ramp's and its period is two of them.
    let sub_edges: Vec<usize> = (1..400).filter(|&i| sub[i] != sub[i - 1]).collect();
    assert_eq!(sub_edges, resets, "the sub is not clocked by the ramp");
    assert_eq!(sub[99], -sub[199], "the sub does not divide by two");
    assert_eq!(sub[99], sub[299], "the sub does not divide by two");
}

#[test]
fn the_pulse_width_is_the_duty_cycle() {
    for pw in [0.1, 0.25, 0.5, 0.75, 0.9] {
        let mut d = JunoDco::new();
        d.set_freq(441.0, 44100.0);
        let high = (0..1000).filter(|_| d.tick(pw).1 > 0.0).count();
        assert!((high as f64 / 1000.0 - pw).abs() < 0.01, "pw {pw} measured {high}/1000");
    }
}

#[test]
fn the_range_switch_moves_an_octave_each_way() {
    assert!((note_to_freq(69, 1) - 440.0).abs() < 1e-9);
    assert!((note_to_freq(69, 0) - 220.0).abs() < 1e-9);
    assert!((note_to_freq(69, 2) - 880.0).abs() < 1e-9);
}
