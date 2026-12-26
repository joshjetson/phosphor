//! The firmware's laws, against the formulas they come from and the
//! measured anchors the research gives (memory `reference_juno106_synthesis`).

use super::super::super::bender::Bender;
use super::super::super::switches::knob_for;
use super::super::curves::*;
use super::super::env_digital::{DigitalEnv, EnvSettings, Stage};
use super::super::firmware::*;
use super::super::*;

const T: f64 = TICK_SECONDS;

fn slider(byte: u8) -> f32 {
    f32::from(byte) / 127.0
}

/// The default panel with some controls moved.
fn panel(edits: &[(usize, f32)]) -> [f32; PARAM_COUNT] {
    let mut p = PARAM_DEFAULTS;
    for &(index, value) in edits {
        p[index] = value;
    }
    p
}

/// One voice playing `note` through `ticks` ticks, as the first key after
/// every key was up: every tick's voltages.
fn play(p: &[f32; PARAM_COUNT], note: u8, lever: Bender, ticks: usize) -> Vec<Cv> {
    let s = Settings::from_panel(p);
    let mut cpu = Firmware::new();
    cpu.rearm_delay();
    cpu.key_on(0, note, true);
    let mut out = [Cv::SILENT; VOICES];
    (0..ticks)
        .map(|_| {
            cpu.tick(&s, lever, &mut out);
            out[0]
        })
        .collect()
}

fn within(got: f64, want: f64, tolerance: f64) -> bool {
    (got - want).abs() <= want.abs() * tolerance
}

// ── Envelope ──

#[test]
fn the_attack_takes_the_measured_times() {
    // Byte, measured seconds.
    for (byte, want) in [(0u8, 0.004), (16, 0.136), (32, 0.271), (64, 0.546), (96, 1.36), (112, 2.24), (127, 3.31)] {
        let got = attack_seconds(byte);
        assert!((got - want).abs() <= T, "attack {byte}: {got:.4} s, measured {want} s");
    }
    assert_eq!(attack_ticks(0), 1, "the fastest attack is one tick");
}

#[test]
fn the_attack_is_a_straight_line() {
    for byte in [40u8, 64, 100, 127] {
        let settings = EnvSettings { attack_step: attack_step(byte), decay_multiplier: 0xFFF4, sustain: ENV_FULL, release_multiplier: 0x1000 };
        let mut env = DigitalEnv::new();
        env.key_on();
        let ticks = attack_ticks(byte);
        let mut at_half = 0;
        for tick in 1..=ticks {
            let level = env.tick(&settings);
            if tick == ticks / 2 {
                at_half = level;
            }
        }
        assert_eq!(env.stage, Stage::Decay, "attack {byte} did not finish in its own time");
        let fraction = f64::from(at_half) / f64::from(ENV_FULL);
        let want = f64::from(ticks / 2) / f64::from(ticks);
        assert!((fraction - want).abs() < 1.5 / f64::from(ticks), "attack {byte} half way: {fraction:.3}, a line gives {want:.3}");
    }
}

#[test]
fn the_release_takes_the_measured_times() {
    // Byte, measured seconds to fall 60 dB.
    for (byte, want) in [(0u8, 0.013), (16, 0.44), (32, 0.87), (64, 4.1), (96, 7.7), (112, 11.8), (127, 25.7)] {
        let got = fall_seconds(byte);
        assert!(within(got, want, 0.02) || (got - want).abs() <= T, "release {byte}: {got:.3} s, measured {want} s");
    }
    // And the measured half-way point of the longest one: 9.7 s.
    let mut env = DigitalEnv { level: ENV_FULL, stage: Stage::Release };
    let settings = EnvSettings { attack_step: 1, decay_multiplier: 0x1000, sustain: 0, release_multiplier: decay_multiplier(127) };
    let ticks = (1..).find(|_| env.tick(&settings) <= ENV_FULL / 2).unwrap();
    let half = f64::from(ticks) * T;
    assert!(within(half, 9.7, 0.02), "release 127 halves in {half:.2} s, measured 9.7 s");
}

#[test]
fn the_decay_falls_toward_sustain_in_a_time_of_its_own() {
    // The multiply works on the distance to the sustain level, so on the
    // shorter settings, where the multiplier does the work, the time to
    // cover 90% of the way does not depend on where sustain is. On the long
    // settings the truncated low bytes take at least a count a tick, a
    // straight line that ends a short drop sooner — the instrument's own
    // arithmetic, kept.
    let ninety = |byte: u8, sustain_byte: u8| {
        let settings = EnvSettings {
            attack_step: 1,
            decay_multiplier: decay_multiplier(byte),
            sustain: sustain_level(sustain_byte),
            release_multiplier: 0x1000,
        };
        let mut env = DigitalEnv { level: ENV_FULL, stage: Stage::Decay };
        let distance = f64::from(ENV_FULL - settings.sustain);
        (1..).find(|_| f64::from(env.tick(&settings) - settings.sustain) <= distance * 0.1).unwrap()
    };
    for byte in [8u8, 16, 32] {
        let (low, high) = (ninety(byte, 26), ninety(byte, 102));
        assert!((f64::from(low) - f64::from(high)).abs() <= f64::from(low) * 0.03 + 1.0, "decay {byte}: {low} ticks to sustain 0.2, {high} to 0.8");
    }
    assert!(ninety(127, 102) < ninety(127, 26), "the long decay's straight tail is gone");
}

#[test]
fn the_envelope_multiply_is_the_cpus() {
    // Three partial products, each one's low byte dropped: 0x01FF × 0xFFFF
    // is 1·255 + (1·255 >> 8) + (255·255 >> 8) = 255 + 0 + 254, one short
    // of the 510 a whole multiply gives.
    assert_eq!(scale(0x01FF, 0xFFFF), 509);
    assert_eq!((0x01FF * 0xFFFF) >> 16, 510);
    assert_eq!(scale(0x3FFF, 0x1000), 1023);
    // The smallest step there is still ends the release.
    let mut env = DigitalEnv { level: ENV_FULL, stage: Stage::Release };
    let settings = EnvSettings { attack_step: 1, decay_multiplier: 0x1000, sustain: 0, release_multiplier: decay_multiplier(0) };
    let ticks = (1..100).find(|_| env.tick(&settings) == 0);
    assert!(ticks.is_some_and(|t| t <= 5), "the fastest release took {ticks:?} ticks");
    assert_eq!(env.stage, Stage::Idle);
}

// ── LFO ──

#[test]
fn the_lfo_runs_at_the_measured_rates() {
    for (byte, want) in [(0u8, 0.036), (16, 1.28), (32, 2.36), (64, 4.54), (96, 8.4), (112, 14.8), (127, 29.5)] {
        let got = lfo_hz(byte);
        assert!(within(got, want, 0.02), "LFO {byte}: {got:.3} Hz, measured {want} Hz");
    }
    // The running triangle keeps that rate: four ramps of whole ticks.
    let step = lfo_step(64);
    let mut lfo = Lfo::new();
    let crossings: Vec<usize> = (0..2000)
        .map(|_| lfo.tick(step))
        .collect::<Vec<_>>()
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[0] <= 0 && w[1] > 0)
        .map(|(i, _)| i)
        .collect();
    let period = (crossings[crossings.len() - 1] - crossings[0]) as f64 / (crossings.len() - 1) as f64;
    assert!(within(1.0 / (period * T), lfo_hz(64), 1e-9), "the counter does not run at the law's rate");
}

#[test]
fn the_lfo_rate_comes_in_whole_ticks() {
    // Two steps that both need five ticks a ramp run at one rate: the
    // quantization the instrument's fast end is known for.
    let period = |step: u16| {
        let mut lfo = Lfo::new();
        let values: Vec<i32> = (0..200).map(|_| lfo.tick(step)).collect();
        values.iter().position(|&v| v == -i32::from(LFO_FULL)).unwrap()
    };
    assert_eq!(period(1800), period(1960));
    assert_ne!(period(1800), period(2100));
}

#[test]
fn the_lfo_delay_holds_then_fades_in_a_straight_line() {
    let byte = 80u8;
    let (hold, fade) = (lfo_hold_ticks(byte), lfo_fade_ticks(byte));
    assert_eq!(hold, 0x4000u32.div_ceil(u32::from(attack_step(byte))), "the hold counts the attack step up to 0x4000");
    assert!(hold >= attack_ticks(byte) && hold <= attack_ticks(byte) + 1);
    assert!(within(f64::from(fade) * T, 1.08, 0.01), "byte 80 fades over {} s", f64::from(fade) * T);
    let mut delay = LfoDelay::new();
    delay.rearm();
    for tick in 0..hold {
        assert_eq!(delay.tick(hold, fade), 0, "audible during the hold at tick {tick}");
    }
    let ramp: Vec<u16> = (0..fade).map(|_| delay.tick(hold, fade)).collect();
    for (k, &amount) in ramp.iter().enumerate() {
        let line = f64::from(LFO_FULL) * (k + 1) as f64 / f64::from(fade);
        assert!((f64::from(amount) - line).abs() < 1.0, "fade tick {k}: {amount}, the line is at {line:.1}");
    }
    assert_eq!(*ramp.last().unwrap(), LFO_FULL, "the fade ends on its own last tick");
    assert!(ramp[ramp.len() - 2] < LFO_FULL, "the fade ended early");
    // No delay at all at the bottom of the slider.
    let mut none = LfoDelay::new();
    none.rearm();
    assert_eq!(none.tick(lfo_hold_ticks(0), lfo_fade_ticks(0)), LFO_FULL);
}

// ── VCF ──

#[test]
fn the_cutoff_law_meets_the_published_points() {
    // Slider byte, hertz at middle C.
    for (byte, want) in [(0u8, 5.7), (16, 19.7), (32, 67.0), (49, 248.0), (64, 796.0), (80, 2700.0), (96, 9300.0), (112, 28_000.0), (127, 50_000.0)] {
        let got = cutoff_hz(i32::from(byte) * 128);
        assert!(within(got, want, 0.05), "cutoff byte {byte}: {got:.1} Hz, measured {want}");
    }
    let octave = cutoff_hz(6272 + 1143) / cutoff_hz(6272);
    assert!(within(octave, 2.0, 0.001), "1143 counts are not an octave: {octave}");
}

#[test]
fn keyboard_follow_is_one_to_one_round_middle_c() {
    // The service manual's VCF test: freq 49, kybd at the top, 248 Hz at C4
    // and 992 Hz at C6.
    let p = panel(&[(P_CUTOFF, slider(49)), (P_KEY_FOLLOW, 1.0), (P_ENV_MOD, 0.0), (P_VCF_LFO, 0.0)]);
    let at = |note: u8| play(&p, note, Bender::default(), 3)[2].cutoff_hz;
    assert!(within(at(60), 248.0, 0.01), "C4: {:.1} Hz", at(60));
    assert!(within(at(84), 992.0, 0.03), "C6: {:.1} Hz", at(84));
    let still = panel(&[(P_CUTOFF, slider(49)), (P_KEY_FOLLOW, 0.0), (P_ENV_MOD, 0.0), (P_VCF_LFO, 0.0)]);
    let flat = |note: u8| play(&still, note, Bender::default(), 3)[2].cutoff_hz;
    assert_eq!(flat(36), flat(96), "keyboard follow at zero still moved the cutoff");
}

#[test]
fn the_envelope_sweeps_the_whole_range_and_the_switch_turns_it_over() {
    let up = panel(&[(P_CUTOFF, 0.0), (P_ENV_MOD, 1.0), (P_KEY_FOLLOW, 0.0), (P_ATTACK, 0.0), (P_SUSTAIN, 1.0)]);
    let top = play(&up, 60, Bender::default(), 3)[2].cutoff_hz;
    assert!(top > 20_000.0, "a full envelope from the bottom reached only {top:.0} Hz");
    let mut down = up;
    down[P_CUTOFF] = 1.0;
    down[P_ENV_POLARITY] = knob_for(1, 2);
    let bottom = play(&down, 60, Bender::default(), 3)[2].cutoff_hz;
    assert!(bottom < cutoff_hz(16_256 - 16_000), "inverted from the top reached only {bottom:.0} Hz");
}

#[test]
fn the_lever_bends_the_filter_three_point_six_octaves() {
    let p = panel(&[(P_CUTOFF, slider(49)), (P_KEY_FOLLOW, 0.0), (P_ENV_MOD, 0.0), (P_VCF_LFO, 0.0), (P_BEND_VCF, 1.0)]);
    let rest = play(&p, 60, Bender::default(), 2)[1].cutoff_hz;
    let bent = play(&p, 60, Bender { bend: 1.0, wheel: 0.0 }, 2)[1].cutoff_hz;
    assert!(within((bent / rest).log2(), 3.6, 0.01), "{:.2} octaves", (bent / rest).log2());
}

// ── Pitch ──

#[test]
fn the_pitch_is_the_key_through_the_range_switch_and_the_bender() {
    for (range, want) in [(0usize, 220.0), (1, 440.0), (2, 880.0)] {
        let p = panel(&[(P_RANGE, knob_for(range, 3)), (P_DCO_LFO, 0.0)]);
        let got = play(&p, 69, Bender::default(), 2)[1].pitch_hz;
        assert!(within(got, want, 1e-9), "range {range}: {got} Hz");
    }
    let p = panel(&[(P_RANGE, knob_for(1, 3)), (P_DCO_LFO, 0.0), (P_BEND_DCO, knob_for(2, 13))]);
    let bent = play(&p, 69, Bender { bend: 1.0, wheel: 0.0 }, 2)[1].pitch_hz;
    assert!(within(bent, 440.0 * 2f64.powf(2.0 / 12.0), 1e-9), "a whole-tone bend gave {bent} Hz");
}

#[test]
fn the_lever_brings_in_vibrato_at_the_lfo_mod_depth() {
    let p = panel(&[(P_DCO_LFO, 0.0), (P_LFO_MOD, 1.0), (P_LFO_RATE, slider(100)), (P_LFO_DELAY, 0.0)]);
    let swing = |wheel: f64| {
        let hz: Vec<f64> = play(&p, 69, Bender { bend: 0.0, wheel }, 200).iter().map(|cv| cv.pitch_hz).collect();
        let (lo, hi) = hz.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &f| (lo.min(f), hi.max(f)));
        12.0 * (hi / lo).log2()
    };
    assert_eq!(swing(0.0), 0.0, "vibrato with the lever at rest");
    let full = swing(1.0);
    assert!(within(full, 2.0 * DCO_LFO_SEMITONES * f64::from(lfo_depth(127)) / 255.0, 0.01), "{full:.2} semitones of vibrato");
}

#[test]
fn the_first_note_after_a_reset_does_not_glide_in() {
    let p = panel(&[(P_PORTA, knob_for(1, 2)), (P_PORTA_TIME, slider(60)), (P_DCO_LFO, 0.0), (P_RANGE, knob_for(1, 3))]);
    let s = Settings::from_panel(&p);
    let mut cpu = Firmware::new();
    let mut out = [Cv::SILENT; VOICES];
    cpu.key_on(0, 36, true);
    cpu.tick(&s, Bender::default(), &mut out);
    cpu.kill();
    cpu.key_on(0, 84, true);
    cpu.tick(&s, Bender::default(), &mut out);
    assert!(within(out[0].pitch_hz, 440.0 * 2f64.powf((84.0 - 69.0) / 12.0), 1e-9), "it glided from the note before the reset");
}

#[test]
fn the_lever_brings_in_vibrato_through_the_lfo_delay() {
    // The delay holds back the panel's vibrato; the player's push on the
    // lever is heard at once.
    let swing = |dco_lfo: f32, lfo_mod: f32, wheel: f64| {
        let p = panel(&[(P_DCO_LFO, dco_lfo), (P_LFO_MOD, lfo_mod), (P_LFO_RATE, slider(100)), (P_LFO_DELAY, 1.0)]);
        let hold = lfo_hold_ticks(127) as usize;
        let hz: Vec<f64> = play(&p, 69, Bender { bend: 0.0, wheel }, hold / 2).iter().map(|cv| cv.pitch_hz).collect();
        let (lo, hi) = hz.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &f| (lo.min(f), hi.max(f)));
        12.0 * (hi / lo).log2()
    };
    assert_eq!(swing(1.0, 0.0, 0.0), 0.0, "the panel's vibrato came through during the hold");
    assert!(swing(0.0, 1.0, 1.0) > 1.0, "the lever's vibrato waited for the delay");
}

#[test]
fn portamento_glides_at_a_constant_rate() {
    let byte = 20u8;
    let eight_foot = (P_RANGE, knob_for(1, 3));
    let p = panel(&[(P_PORTA, knob_for(1, 2)), (P_PORTA_TIME, slider(byte)), (P_DCO_LFO, 0.0), eight_foot]);
    let s = Settings::from_panel(&p);
    let mut cpu = Firmware::new();
    let mut out = [Cv::SILENT; VOICES];
    cpu.key_on(0, 48, true);
    cpu.tick(&s, Bender::default(), &mut out);
    cpu.key_on(0, 60, true);
    let semitones: Vec<f64> = (0..400)
        .map(|_| {
            cpu.tick(&s, Bender::default(), &mut out);
            12.0 * (out[0].pitch_hz / 440.0).log2() + 69.0
        })
        .collect();
    let rate = f64::from(portamento_step(byte)) / 256.0;
    assert!((semitones[0] - (48.0 + rate)).abs() < 1e-9, "the first tick moved {}", semitones[0] - 48.0);
    assert!((semitones[9] - semitones[8] - rate).abs() < 1e-9, "the glide is not a constant step");
    let arrived = semitones.iter().position(|&s| (s - 60.0).abs() < 1e-9).unwrap();
    assert_eq!(arrived + 1, (12.0 * 256.0 / f64::from(portamento_step(byte))).ceil() as usize);
    // Off is a jump, whatever the time slider says.
    let off = panel(&[(P_PORTA, knob_for(0, 2)), (P_PORTA_TIME, slider(byte)), (P_DCO_LFO, 0.0), eight_foot]);
    assert!(within(play(&off, 60, Bender::default(), 1)[0].pitch_hz, 261.6256, 1e-4));
}

// ── PWM and VCA ──

#[test]
fn the_pulse_width_runs_from_square_to_ninety_five_percent() {
    let at = |pwm: u8, mode: usize| {
        let p = panel(&[(P_PWM, slider(pwm)), (P_PWM_MODE, knob_for(mode, 2))]);
        play(&p, 60, Bender::default(), 2)[1].pulse_width
    };
    assert_eq!(at(0, 1), 0.5);
    assert!(within(at(105, 1), 0.95, 1e-9));
    assert!(within(at(127, 1), 0.95, 1e-9), "past the converter's top the width holds");
}

#[test]
fn the_gate_switch_plays_the_key_not_the_envelope() {
    let p = panel(&[(P_VCA_MODE, knob_for(1, 2)), (P_ATTACK, 1.0)]);
    let cvs = play(&p, 60, Bender::default(), 3);
    assert!(cvs.iter().all(|cv| cv.vca == 1.0), "GATE did not open at once");
    let env = panel(&[(P_VCA_MODE, knob_for(0, 2)), (P_ATTACK, 1.0)]);
    assert!(play(&env, 60, Bender::default(), 3)[2].vca < 0.01, "ENV followed the key, not the slow attack");
}
