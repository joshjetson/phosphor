//! The pictures against the code they picture, tick by tick and sample by
//! sample, as the Juno-60's are held against its voice.

use super::super::super::ladder::{gain_for, ringing_at, Ladder};
use super::super::super::switches::knob_for;
use super::super::circuits::OutputHpf;
use super::super::curves::*;
use super::super::env_digital::{DigitalEnv, EnvSettings};
use super::super::firmware::{Lfo, LfoDelay};
use super::super::*;
use super::render::RATE;

fn slider(byte: u8) -> f32 {
    f32::from(byte) / 127.0
}

/// The drawn envelope against the CPU's, at every tick: held until the
/// decay has landed on the sustain level, then let go.
#[test]
fn the_drawn_envelope_is_the_running_envelope() {
    // Attack, decay, sustain, release bytes: quick and slow, low and high.
    for [a, d, s, r] in [[0u8, 40, 64, 50], [30, 64, 90, 80], [10, 110, 40, 120], [64, 20, 0, 30], [5, 127, 100, 127]] {
        let mut params = PARAM_DEFAULTS;
        for (index, byte) in [(P_ATTACK, a), (P_DECAY, d), (P_SUSTAIN, s), (P_RELEASE, r)] {
            params[index] = slider(byte);
        }
        let shape = filter_env(&params);
        let settings = EnvSettings {
            attack_step: attack_step(a),
            decay_multiplier: decay_multiplier(d),
            sustain: sustain_level(s),
            release_multiplier: decay_multiplier(r),
        };
        let mut env = DigitalEnv::new();
        env.key_on();
        let gate_tick = ((shape.attack + shape.decay) / TICK_SECONDS) as usize + 20;
        let gate = gate_tick as f64 * TICK_SECONDS;
        let end = gate_tick + (shape.release / TICK_SECONDS) as usize + 20;
        for tick in 1..end {
            if tick == gate_tick + 1 {
                env.key_off();
            }
            let running = f64::from(env.tick(&settings)) / f64::from(ENV_FULL);
            let drawn = shape.level(gate, tick as f64 * TICK_SECONDS);
            assert!((running - drawn).abs() < 0.02, "ADSR {a}/{d}/{s}/{r} tick {tick}: running {running:.4}, drawn {drawn:.4}");
        }
    }
}

/// The time the picture gives a fall against the ticks the CPU takes to
/// come within the tail of its target, over the envelope's own levels
/// rather than the distance alone.
#[test]
fn the_drawn_falls_take_the_running_time() {
    const TAIL: u16 = FALL_TAIL as u16;
    for byte in [8u8, 32, 64, 96, 127] {
        for target in [0u16, 0x2000, 0x3800] {
            let (seconds, _) = fall(decay_multiplier(byte), ENV_FULL - target);
            let settings = EnvSettings { attack_step: 1, decay_multiplier: decay_multiplier(byte), sustain: target, release_multiplier: 0x1000 };
            let mut env = DigitalEnv { level: ENV_FULL, stage: super::super::env_digital::Stage::Decay };
            let ticks = (1..).find(|_| env.tick(&settings) <= target + TAIL).unwrap();
            let running = f64::from(ticks) * TICK_SECONDS;
            assert!((seconds - running).abs() <= TICK_SECONDS, "byte {byte} to {target}: drawn {seconds:.3} s, running {running:.3} s");
        }
    }
}

/// The drawn response against a voice's ladder and the output high-pass,
/// fed a sine small enough that the saturators are unity.
#[test]
fn the_drawn_filter_is_the_running_filter() {
    for (hpf, resonance) in [(0usize, 0u8), (1, 64), (2, 100), (3, 0)] {
        let mut params = PARAM_DEFAULTS;
        params[P_CUTOFF] = slider(70);
        params[P_RESO] = slider(resonance);
        params[P_HPF] = knob_for(hpf, 4);
        let res = f64::from(resonance) / 127.0;
        let g = gain_for(ringing_at(filter_corner_hz(&params), res, RATE), RATE);
        for hz in [40.0, 150.0, 400.0, 1_000.0, 1_500.0, 4_000.0] {
            let (mut ladder, mut high_pass) = (Ladder::new(), OutputHpf::new(RATE));
            let amp = 1e-4;
            let total = (RATE * 0.5) as usize;
            let mut peak = 0.0f64;
            for i in 0..total {
                let x = amp * (std::f64::consts::TAU * hz * i as f64 / RATE).sin();
                let y = high_pass.process(ladder.process(x, g, res), hpf);
                if i > total / 2 {
                    peak = peak.max(y.abs());
                }
            }
            let measured = 20.0 * (peak / amp).log10();
            let drawn = filter_db(&params, hz, RATE);
            if drawn < -50.0 {
                assert!(measured < -45.0, "hpf {hpf} res {resonance} at {hz} Hz: measured {measured:.2}");
                continue;
            }
            assert!((measured - drawn).abs() < 0.3, "hpf {hpf} res {resonance} at {hz} Hz: measured {measured:.2}, drawn {drawn:.2}");
        }
    }
}

/// The drawn LFO against the CPU's, tick by tick: silent through the hold,
/// fading in, then the triangle, within the one step a tick the counter
/// moves.
#[test]
fn the_drawn_lfo_is_the_running_lfo() {
    for (rate, delay) in [(64u8, 40u8), (20, 0), (100, 90)] {
        let mut params = PARAM_DEFAULTS;
        params[P_LFO_RATE] = slider(rate);
        params[P_LFO_DELAY] = slider(delay);
        let picture = lfo_picture(&params);
        let (step, hold, fade) = (lfo_step(rate), lfo_hold_ticks(delay), lfo_fade_ticks(delay));
        let (mut lfo, mut ramp) = (Lfo::new(), LfoDelay::new());
        ramp.rearm();
        let tolerance = f64::from(step) / f64::from(LFO_FULL) + 0.01;
        for tick in 1..2_000u32 {
            let running = f64::from(lfo.tick(step)) * f64::from(ramp.tick(hold, fade)) / f64::from(LFO_FULL) / f64::from(LFO_FULL);
            let drawn = picture.level(f64::from(tick) * TICK_SECONDS);
            assert!((running - drawn).abs() < tolerance, "rate {rate} delay {delay} tick {tick}: running {running:.3}, drawn {drawn:.3}");
        }
    }
}
