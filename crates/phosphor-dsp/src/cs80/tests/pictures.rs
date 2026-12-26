//! Each drawn picture against the part of the instrument it draws.

use super::super::channel::ChannelPanel;
use super::super::env::{Env, Rates};
use super::super::filters::{Corners, Filters};
use super::super::sub_osc::SubOsc;
use super::*;

/// The VCA envelope drawn is the one the voice runs, on both channels.
#[test]
fn the_drawn_amp_envelope_is_the_running_one() {
    let p = PARAM_DEFAULTS;
    for (channel, shape) in [(0, amp_env::<0>(&p)), (1, amp_env::<1>(&p))] {
        let panel = ChannelPanel::read(&p, channel, RATE, RATE);
        let levels = panel.amp_levels();
        let mut env = Env::new();
        env.gate_on();
        let gate = 0.5;
        for n in 0..(RATE as usize) {
            if n == (gate * RATE) as usize {
                env.gate_off();
            }
            let running = env.tick(&levels, &panel.amp_rates, None);
            let drawn = shape.level(gate, (n + 1) as f64 / RATE);
            assert!((running - drawn).abs() < 2e-3, "channel {channel} at {n}: {running} vs {drawn}");
        }
    }
}

/// The VCF envelope drawn is the running one on its own scale: IL at the
/// bottom, AL at the top.
#[test]
fn the_drawn_filter_envelope_is_the_running_one() {
    let p = PARAM_DEFAULTS;
    let shape = filter_env::<0>(&p);
    let panel = ChannelPanel::read(&p, 0, RATE, RATE);
    let levels = panel.filter_levels;
    let rates = Rates::new(shape.attack, shape.decay, shape.release, RATE);
    let mut env = Env::new();
    env.gate_on();
    for n in 0..24_000 {
        let running = (env.tick(&levels, &rates, None) - levels.start) / (levels.peak - levels.start);
        let drawn = shape.level(1.0, (n + 1) as f64 / RATE);
        assert!((running - drawn).abs() < 2e-3, "{n}: {running} vs {drawn}");
    }
    let mut flat = p;
    flat[ch(0, C_IL)] = 0.0;
    flat[ch(0, C_AL)] = 0.0;
    assert_eq!(filter_env::<0>(&flat).level(0.5, 0.2), 0.0);
}

/// The filter drawn is the filter that runs: a sine's gain through the
/// pair at the corners the picture names matches the closed form.
#[test]
fn the_drawn_filter_is_the_running_filter() {
    let mut p = PARAM_DEFAULTS;
    p[ch(1, C_HPF)] = 0.35;
    p[ch(1, C_RES_H)] = 0.6;
    p[ch(1, C_LPF)] = 0.55;
    p[ch(1, C_RES_L)] = 0.8;
    let panel = ChannelPanel::read(&p, 1, RATE, RATE);
    let low = filter_corner_hz::<1>(&p);
    let high = low * (super::super::curves::cutoff_hz(0.35) / super::super::curves::cutoff_hz(0.55));
    let corners = Corners { high_hz: high, high_q: panel.high_q, low_hz: low, low_q: panel.low_q };
    for hz in [100.0, 400.0, 1_000.0, 3_000.0, 9_000.0] {
        let mut filters = Filters::default();
        filters.set(&corners, RATE);
        let mut peak = 0.0f64;
        for i in 0..48_000 {
            let y = filters.tick((std::f64::consts::TAU * hz * i as f64 / RATE).sin());
            if i > 24_000 {
                peak = peak.max(y.abs());
            }
        }
        let measured = 20.0 * peak.log10();
        let drawn = filter_db::<1>(&p, hz, RATE);
        assert!((measured - drawn).abs() < 0.1, "{hz} Hz: {measured:.2} dB measured, {drawn:.2} drawn");
    }
}

/// The sub oscillator drawn is the one that runs, for every periodic
/// function.
#[test]
fn the_drawn_sub_oscillator_is_the_running_one() {
    for function in 0..4 {
        let mut p = PARAM_DEFAULTS;
        p[P_SUB_FUNCTION] = crate::switch::knob_for(function, SUB_FUNCTIONS.len());
        p[P_SUB_SPEED] = 0.6;
        let picture = lfo_picture(&p);
        let mut sub = SubOsc::new();
        let seconds = TICK as f64 / RATE;
        for n in 1..2_000 {
            let running = sub.tick(function, picture.hz, seconds);
            let drawn = picture.level(n as f64 * seconds);
            let edge = function != 0 && (running - drawn).abs() > 1.0;
            assert!((running - drawn).abs() < 1e-6 || edge, "function {function} tick {n}: {running} vs {drawn}");
        }
    }
}
