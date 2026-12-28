//! The panel: its order, its switches, and the factory chart loading into it.

use super::*;

#[test]
fn the_panel_is_in_front_panel_order() {
    // The order is the instrument's, left to right, and the editor shows
    // the parameter block in index order — so this is the layout a player
    // sees. Sessions store the block positionally, which is what makes the
    // order worth pinning down in a test.
    assert_eq!(PARAM_NAMES[P_PATCH], "patch");
    assert_eq!(&PARAM_NAMES[P_LFO_RATE..=P_LFO_DELAY], &["lfo rate", "lfo dly"]);
    assert_eq!(
        &PARAM_NAMES[P_DCO_LFO..=P_RANGE],
        &["dco lfo", "pwm", "pwm mode", "pulse", "saw", "sub", "noise", "range"]
    );
    assert_eq!(PARAM_NAMES[P_HPF], "hpf");
    assert_eq!(
        &PARAM_NAMES[P_CUTOFF..=P_KEY_FOLLOW],
        &["freq", "res", "env pol", "env mod", "vcf lfo", "kybd"]
    );
    assert_eq!(&PARAM_NAMES[P_VCA_MODE..=P_LEVEL], &["vca", "level"]);
    assert_eq!(
        &PARAM_NAMES[P_ATTACK..=P_RELEASE],
        &["attack", "decay", "sustain", "release"]
    );
    assert_eq!(PARAM_NAMES[P_CHORUS], "chorus");
    assert_eq!(PARAM_COUNT, 25);
}

#[test]
fn every_engine_control_is_reachable() {
    // The defect this guards: nine of the panel's controls existed in the
    // engine and had no parameter, so PWM, noise, the HPF, keyboard
    // follow, filter LFO, the LFO delay and the VCA switch could not be
    // touched. A control the engine reads has to have an index.
    // Held, then released, so the release slider has something to do.
    fn render(s: &mut Juno60Synth) -> Vec<f32> {
        let mut out = process_buffers(s, &[note_on(72, 100, 0)], 40);
        out.extend(process_buffers(s, &[note_off(72, 0)], 40));
        out
    }
    for (index, name) in PARAM_NAMES.iter().enumerate() {
        if index == P_PATCH { continue; }
        let mut low = Juno60Synth::new();
        low.init(44100.0, 64);
        let mut high = Juno60Synth::new();
        high.init(44100.0, 64);
        // Every source running, so no control is masked by a dead path.
        for synth in [&mut low, &mut high] {
            synth.set_parameter(P_SAW, knob_for(1, 2));
            synth.set_parameter(P_PULSE, knob_for(1, 2));
            synth.set_parameter(P_SUB, 0.5);
            synth.set_parameter(P_NOISE, 0.2);
            synth.set_parameter(P_DCO_LFO, 0.3);
            synth.set_parameter(P_VCF_LFO, 0.3);
            synth.set_parameter(P_KEY_FOLLOW, 0.5);
            synth.set_parameter(P_ENV_MOD, 0.4);
            synth.set_parameter(P_PWM, 0.5);
            synth.set_parameter(P_LFO_RATE, 0.3);
            // A short envelope, so that 58 ms of held note reaches the
            // decay segment and the sustain level.
            synth.set_parameter(P_ATTACK, 0.0);
            synth.set_parameter(P_DECAY, 0.3);
            synth.set_parameter(P_SUSTAIN, 0.4);
            synth.set_parameter(P_RELEASE, 0.3);
        }
        low.set_parameter(index, 0.0);
        high.set_parameter(index, 1.0);
        let a = render(&mut low);
        let b = render(&mut high);
        let diff: f32 = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1e-4, "parameter {index} ({name}) changes nothing: diff={diff}");
    }
}

#[test]
fn switches_step_one_position_per_press() {
    // A float-fraction stepper walks a switch a fraction of a position at
    // a time and stalls on the boundary; the DX7's bank knob did exactly
    // that. Every switch here steps by index.
    for index in 0..PARAM_COUNT {
        let Some(count) = discrete_steps(index) else {
            assert_eq!(step_discrete(index, 0.42, true), 0.42, "slider {index} moved");
            continue;
        };
        let mut knob = knob_for(0, count);
        for step in 1..count {
            knob = step_discrete(index, knob, true);
            assert_eq!(selector(knob, count), step, "param {index} up to {step}");
        }
        knob = step_discrete(index, knob, true);
        assert_eq!(selector(knob, count), count - 1, "param {index} ran off the top");
        for step in (0..count - 1).rev() {
            knob = step_discrete(index, knob, false);
            assert_eq!(selector(knob, count), step, "param {index} down to {step}");
        }
        knob = step_discrete(index, knob, false);
        assert_eq!(selector(knob, count), 0, "param {index} ran off the bottom");
    }
}

#[test]
fn switch_labels_read_as_the_panel_does() {
    assert_eq!(discrete_label(P_PATCH, 0.0), Some("11 STRINGS 1"));
    assert_eq!(discrete_label(P_RANGE, knob_for(0, 3)), Some("16'"));
    assert_eq!(discrete_label(P_RANGE, knob_for(1, 3)), Some("8'"));
    assert_eq!(discrete_label(P_RANGE, knob_for(2, 3)), Some("4'"));
    // The PWM switch reads down the panel, LFO at the top.
    assert_eq!(discrete_label(P_PWM_MODE, knob_for(0, 3)), Some("LFO"));
    assert_eq!(discrete_label(P_PWM_MODE, knob_for(1, 3)), Some("MAN"));
    assert_eq!(discrete_label(P_PWM_MODE, knob_for(2, 3)), Some("ENV"));
    assert_eq!(discrete_label(P_VCA_MODE, knob_for(0, 2)), Some("ENV"));
    assert_eq!(discrete_label(P_VCA_MODE, knob_for(1, 2)), Some("GATE"));
    assert_eq!(discrete_label(P_ENV_POLARITY, knob_for(1, 2)), Some("inv"));
    assert_eq!(discrete_label(P_CHORUS, knob_for(3, 4)), Some("I+II"));
    assert_eq!(discrete_label(P_HPF, knob_for(2, 4)), Some("2"));
    assert_eq!(discrete_label(P_CUTOFF, 0.5), None);
    // Out-of-range knobs are labelled, not panicked on: `params` is public.
    assert_eq!(discrete_label(P_RANGE, 9.0), Some("4'"));
    assert_eq!(discrete_label(P_RANGE, -1.0), Some("16'"));
}

#[test]
fn patch_zero_is_the_default_parameter_block() {
    let loaded = Juno60Synth::params_for_patch(0.0);
    for i in 0..PARAM_COUNT {
        assert!(
            (loaded[i] - PARAM_DEFAULTS[i]).abs() < 5e-4,
            "default {i} ({}) is {} but patch 0 loads {}",
            PARAM_NAMES[i], PARAM_DEFAULTS[i], loaded[i]
        );
    }
}

#[test]
fn preset_round_trip() {
    // Chart to panel to engine. Every column of every row has to arrive in
    // the control it belongs to and come back out in the engine's units —
    // the defect this catches is a preset loaded one slot out, which is
    // silent about itself and audible about nothing else.
    for (pi, c) in BANK.iter().enumerate() {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let name = c.name;
        let got = s.active_patch();
        let close = |got: f64, want: f32, what: &str| {
            assert!(
                (got - f64::from(want)).abs() < 1e-6,
                "{name} {what}: {got} where the chart says {want}"
            );
        };
        assert!((got.lfo_rate - lfo_hz(f64::from(c.lfo[0]))).abs() < 1e-9, "{name} lfo rate");
        close(got.lfo_delay, c.lfo[1], "lfo delay");
        close(got.lfo_to_pitch, c.dco[0], "dco lfo");
        close(got.pwm_depth, c.dco[1] * PW_SWING as f32, "pwm depth");
        assert_eq!(got.pwm_mode, c.pwm_mode, "{name} pwm mode");
        assert_eq!(got.pulse, c.waves[0], "{name} pulse");
        assert_eq!(got.saw, c.waves[1], "{name} saw");
        close(got.sub_level, if c.waves[2] { c.dco[2] } else { 0.0 }, "sub");
        close(got.noise_level, c.dco[3], "noise");
        assert_eq!(got.range, c.range, "{name} range");
        assert_eq!(got.hpf, c.hpf, "{name} hpf");
        close(got.cutoff, c.vcf[0], "cutoff");
        close(got.resonance, c.vcf[1], "resonance");
        close(got.env_mod.abs(), c.vcf[2], "env mod");
        assert_eq!(got.env_mod < 0.0, c.invert && c.vcf[2] > 0.0, "{name} env polarity");
        close(got.lfo_to_filter, c.vcf[3], "vcf lfo");
        close(got.key_follow, c.vcf[4], "kybd");
        assert_eq!(got.vca_gate, c.gate, "{name} vca");
        close(got.level, c.level, "level");
        for (i, (seconds, want)) in [
            (got.attack, attack_seconds(f64::from(c.env[0]))),
            (got.decay, decay_seconds(f64::from(c.env[1]))),
            (got.release, decay_seconds(f64::from(c.env[3]))),
        ].iter().enumerate() {
            assert!((seconds - want).abs() < 1e-9, "{name} env time {i}");
        }
        close(got.sustain, c.env[2], "sustain");
        assert_eq!(got.chorus, c.chorus, "{name} chorus");
    }
}

/// The range's shift in semitones is the footage the voices play.
#[test]
fn the_key_shift_is_the_footage_played() {
    for range in 0..3u8 {
        let mut params = vec![0.5; PARAM_COUNT];
        params[P_RANGE] = knob_for(usize::from(range), 3);
        let heard = 12.0 * (super::super::voice::note_to_freq(60, range) / super::super::voice::note_to_freq(60, 1)).log2();
        assert_eq!(f64::from(key_shift(&params)), heard.round(), "range {range}");
    }
}
