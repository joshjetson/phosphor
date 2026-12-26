use super::*;

fn note_on(note: u8, vel: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x90, data1: note, data2: vel }
}
fn note_off(note: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0x80, data1: note, data2: 0 }
}
fn cc(cc_num: u8, val: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: 0xB0, data1: cc_num, data2: val }
}

fn process_buffers(synth: &mut Juno60Synth, events: &[MidiEvent], count: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut out = vec![0.0f32; 64];
    synth.process(&[], &mut [&mut out], events);
    all.extend_from_slice(&out);
    for _ in 1..count {
        out.fill(0.0);
        synth.process(&[], &mut [&mut out], &[]);
        all.extend_from_slice(&out);
    }
    all
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().map(|v| v.abs()).fold(0.0f32, f32::max)
}

#[test]
fn silence_with_no_input() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    let out = process_buffers(&mut s, &[], 1);
    assert!(out.iter().all(|&v| v == 0.0));
}

#[test]
fn sound_on_note_on() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    // 200 buffers, not 4: the output carries a headroom trim, so five
    // milliseconds of attack is not enough signal to tell "sounding" from
    // "silent" with any margin.
    let out = process_buffers(&mut s, &[note_on(60, 100, 0)], 200);
    assert!(peak(&out) > 0.005, "peak={}", peak(&out));
}

#[test]
fn silent_after_release() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    s.set_parameter(P_RELEASE, 0.05);
    process_buffers(&mut s, &[note_on(60, 100, 0)], 2);
    process_buffers(&mut s, &[note_off(60, 0)], 3000);
    let out = process_buffers(&mut s, &[], 1);
    assert!(peak(&out) < 0.001, "peak={}", peak(&out));
}

#[test]
fn output_is_finite() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    let out = process_buffers(&mut s, &[note_on(60, 127, 0)], 1000);
    assert!(out.iter().all(|v| v.is_finite()));
}

#[test]
fn polyphony() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    let events = [note_on(60, 100, 0), note_on(64, 100, 0), note_on(67, 100, 0)];
    let out = process_buffers(&mut s, &events, 200);
    assert!(peak(&out) > 0.005 && peak(&out) < 1.0, "peak={}", peak(&out));
}

#[test]
fn all_patches_produce_sound() {
    for pi in 0..PATCH_COUNT {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let out = process_buffers(&mut s, &[note_on(60, 100, 0)], 2000);
        assert!(
            peak(&out) > 0.001,
            "patch {} {} {} is silent: peak={}",
            pi, PATCH_NUMBERS[pi], PATCH_NAMES[pi], peak(&out)
        );
    }
}

#[test]
fn all_patches_finite() {
    for pi in 0..PATCH_COUNT {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let out = process_buffers(&mut s, &[note_on(60, 127, 0)], 500);
        assert!(out.iter().all(|v| v.is_finite()), "Patch {} finite", pi);
    }
}

#[test]
fn the_patch_knob_lands_on_the_patch_it_names() {
    // 56 patches is enough that dividing the index by the count misses:
    // the quotient can land a hair below its own step and select the patch
    // before it. Every index has to answer to its own name, both through
    // the label and through the block that loads.
    for (pi, label) in PATCH_LABELS.iter().enumerate() {
        let knob = patch_knob(pi);
        assert_eq!(selector(knob, PATCH_COUNT), pi, "patch {pi} knob {knob}");
        assert_eq!(discrete_label(P_PATCH, knob), Some(*label));
        let mut s = Juno60Synth::new();
        s.set_parameter(P_PATCH, knob);
        assert_eq!(s.current_patch_index(), pi);
    }
}

#[test]
fn the_bank_is_the_factory_bank() {
    // Seven banks of eight, numbered as the instrument numbers them, in
    // factory order. A row inserted or dropped shows up here rather than
    // as a patch that answers to the wrong name.
    assert_eq!(PATCH_COUNT, 56);
    for (i, number) in PATCH_NUMBERS.iter().enumerate() {
        let want = format!("{}{}", i / 8 + 1, i % 8 + 1);
        assert_eq!(*number, want, "patch {i} is numbered {number}");
    }
    assert_eq!(PATCH_NAMES[0], "STRINGS 1");
    assert_eq!(PATCH_NAMES[PATCH_COUNT - 1], "SYNTHESIZER DRUM");
    // The number is what a player calls the patch, so it leads the label.
    for (i, label) in PATCH_LABELS.iter().enumerate() {
        assert!(
            label.starts_with(PATCH_NUMBERS[i]),
            "label {label:?} does not start with its patch number"
        );
        assert!(label.chars().count() <= 12, "label {label:?} is too wide for the panel");
    }
}

#[test]
fn the_self_oscillating_bank_speaks() {
    // "Bank 7 (71 to 78) includes the patches whose sound sources are VCF
    // self-oscillation" — the manual. Two of the eight have no oscillator,
    // no sub and no noise at all, so the only thing that can make a sound
    // is the filter ringing, and the only thing that can start it is the
    // ringing it was already doing when the key went down. All eight have
    // to speak, and inside their own attack rather than eventually: they
    // are percussive, and the quickest of them has decayed away by 300 ms.
    //
    // The floor is 12 dB under the quietest of the eight as measured
    // (0.0018, 77 SURF), not a round number: these patches are quiet, and
    // the point of the assertion is to catch silence, not to pin a level.
    for pi in 48..PATCH_COUNT {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_PATCH, patch_knob(pi));
        // 116 ms, which is inside the shortest decay in the bank.
        let out = process_buffers(&mut s, &[note_on(60, 100, 0)], 80);
        assert!(
            peak(&out) > 4e-4,
            "patch {} {} peaks at {} in its first 116 ms",
            PATCH_NUMBERS[pi], PATCH_NAMES[pi], peak(&out)
        );
    }
}

#[test]
fn chorus_changes_sound() {
    let mut s1 = Juno60Synth::new();
    s1.init(44100.0, 64);
    s1.set_parameter(P_CHORUS, knob_for(0, 4)); // off
    let dry = process_buffers(&mut s1, &[note_on(60, 100, 0)], 8);

    let mut s2 = Juno60Synth::new();
    s2.init(44100.0, 64);
    s2.set_parameter(P_CHORUS, knob_for(3, 4)); // I+II
    let wet = process_buffers(&mut s2, &[note_on(60, 100, 0)], 8);

    let diff: f32 = dry.iter().zip(wet.iter()).map(|(a, b)| (a - b).abs()).sum();
    assert!(diff > 0.01, "Chorus should change sound, diff={diff}");
}

#[test]
fn cc120_kills() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    process_buffers(&mut s, &[note_on(60, 100, 0)], 2);
    process_buffers(&mut s, &[cc(120, 0, 0)], 1);
    let out = process_buffers(&mut s, &[], 1);
    assert!(out.iter().all(|&v| v == 0.0));
}

#[test]
fn all_params_readable() {
    let s = Juno60Synth::new();
    assert_eq!(s.parameter_count(), PARAM_COUNT);
    for i in 0..PARAM_COUNT {
        assert!(s.parameter_info(i).is_some());
        let val = s.get_parameter(i);
        assert!((0.0..=1.0).contains(&val), "param {i} = {val}");
    }
}

#[test]
fn sample_accurate_midi() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 128);
    s.set_parameter(P_ATTACK, 0.0);
    let mut out = vec![0.0f32; 128];
    s.process(&[], &mut [&mut out], &[note_on(60, 100, 64)]);
    let pre = peak(&out[..64]);
    let post = peak(&out[64..]);
    assert!(pre < 0.001, "pre={pre}");
    assert!(post > 0.001, "post={post}");
}

// ── Panel ──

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

// ── DCO ──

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

// ── Filter ──

/// Magnitude of the response of `f` at `hz`, by impulse response.
fn magnitude_at(response: &[f64], hz: f64, sr: f64) -> f64 {
    let w = TWO_PI * hz / sr;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in response.iter().enumerate() {
        let p = w * n as f64;
        re += v * p.cos();
        im -= v * p.sin();
    }
    (re * re + im * im).sqrt()
}

fn filter_response(cutoff_norm: f64, res: f64) -> Vec<f64> {
    let mut f = JunoFilter::new();
    (0..16384)
        .map(|i| f.process(if i == 0 { 1e-3 } else { 0.0 }, cutoff_norm, res, 44100.0) / 1e-3)
        .collect()
}

#[test]
fn the_filter_is_four_pole_at_the_frequency_it_says() {
    // The shape was always four poles; the frequency was not. A naive
    // integrator puts a section half an octave-count below its
    // coefficient, so the slider marked 316 Hz measured 74 Hz at -3 dB
    // where four poles put it at 137, and the response at the marked
    // frequency was 27 dB down instead of 12.
    //
    // The reference is the analog cascade itself, 1/(1+(f/f0)^2)^2, which
    // is 12 dB down at the cutoff and only reaches its full 24 dB/octave
    // well above it — 21.3 dB across the first octave, 23.3 across the
    // second. Matching the curve is the stronger claim than matching an
    // asymptote.
    let sr = 44100.0;
    for norm in [0.3, 0.5] {
        let ir = filter_response(norm, 0.0);
        let f0 = cutoff_hz(norm);
        let at_dc = magnitude_at(&ir, 5.0, sr);
        for multiple in [1.0f64, 2.0, 4.0, 8.0] {
            let want = -40.0 * (1.0 + multiple * multiple).log10();
            let got = 20.0 * (magnitude_at(&ir, f0 * multiple, sr) / at_dc).log10();
            assert!(
                (got - want).abs() < 0.6,
                "cutoff {f0:.0} Hz at {multiple}x: {got:.1} dB, four poles owe {want:.1} dB"
            );
        }
    }
}

#[test]
fn resonance_peaks_and_then_oscillates() {
    let sr = 44100.0;
    let norm = 0.5;
    let f0 = cutoff_hz(norm);
    let flat = filter_response(norm, 0.0);
    let mut previous = 20.0 * (magnitude_at(&flat, f0, sr) / magnitude_at(&flat, 5.0, sr)).log10();
    for res in [0.4, 0.7, 0.9] {
        let ir = filter_response(norm, res);
        let peak = 20.0 * (magnitude_at(&ir, f0, sr) / magnitude_at(&flat, 5.0, sr)).log10();
        assert!(peak > previous + 3.0, "resonance {res} added {:.1} dB", peak - previous);
        previous = peak;
    }
    // Self-oscillation: kicked once, still ringing a second later with no
    // input at all.
    let mut f = JunoFilter::new();
    for _ in 0..64 { f.process(0.5, norm, 1.0, sr); }
    let mut tail = 0.0f64;
    for i in 0..(sr as usize) {
        let out = f.process(0.0, norm, 1.0, sr);
        if i > sr as usize - 4410 { tail = tail.max(out.abs()); }
    }
    assert!(tail > 0.01, "the filter does not self-oscillate: tail {tail:.5}");
}

#[test]
fn the_hpf_corners_are_the_measured_ones() {
    // 154, 339 and 720 Hz on a Juno-60. The first of the three used to be
    // 225 Hz, which is the Juno-106's corner, not this instrument's.
    let sr = 44100.0;
    for (position, want) in HPF_CORNERS.iter().enumerate() {
        let mut h = JunoHpf::new();
        let ir: Vec<f64> = (0..16384)
            .map(|i| h.process(if i == 0 { 1.0 } else { 0.0 }, position as u8 + 1, sr))
            .collect();
        let passband = magnitude_at(&ir, 15000.0, sr);
        let at_corner = magnitude_at(&ir, *want, sr);
        let drop = 20.0 * (at_corner / passband).log10();
        assert!((drop + 3.0).abs() < 0.3, "position {position}: {drop:.2} dB at {want} Hz");
        let a = magnitude_at(&ir, want / 4.0, sr);
        let b = magnitude_at(&ir, want / 8.0, sr);
        let slope = 20.0 * (a / b).log10();
        assert!((slope - 6.0).abs() < 0.5, "position {position}: {slope:.1} dB/oct");
    }
    let mut h = JunoHpf::new();
    assert_eq!(h.process(0.7, 0, sr), 0.7, "position 0 is not a bypass");
}

// ── Envelope ──

fn stage_seconds(mut env: JunoEnvelope, stage: EnvStage) -> f64 {
    let mut n = 0u64;
    while env.stage == stage && n < 44100 * 200 {
        env.tick();
        n += 1;
    }
    n as f64 / 44100.0
}

#[test]
fn the_envelope_takes_the_time_the_slider_says() {
    // The defect: decay and release used their slider value as a *time
    // constant* and ran on for 6.9 of them, so the panel's 12 s took 83 s
    // to finish. Every segment now takes the time it advertises.
    for slider in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let want_attack = attack_seconds(slider);
        let want = decay_seconds(slider);

        let mut e = JunoEnvelope::new(44100.0);
        e.set_times(want_attack, 100.0, 100.0);
        e.sustain = 1.0;
        e.trigger();
        let measured = stage_seconds(e, EnvStage::Attack);
        assert!((measured - want_attack).abs() < want_attack * 0.02 + 0.001,
                "attack {slider}: {measured:.3} s for a {want_attack:.3} s setting");

        let mut e = JunoEnvelope::new(44100.0);
        e.set_times(0.0005, want, 100.0);
        e.sustain = 0.0;
        e.level = 1.0;
        e.enter_decay();
        let measured = stage_seconds(e, EnvStage::Decay);
        assert!((measured - want).abs() < want * 0.02 + 0.002,
                "decay {slider}: {measured:.3} s for a {want:.3} s setting");

        let mut e = JunoEnvelope::new(44100.0);
        e.set_times(0.0005, 100.0, want);
        e.level = 1.0;
        e.stage = EnvStage::Sustain;
        e.release_env();
        let measured = stage_seconds(e, EnvStage::Release);
        assert!((measured - want).abs() < want * 0.02 + 0.002,
                "release {slider}: {measured:.3} s for a {want:.3} s setting");
    }
}

#[test]
fn the_envelope_taper_matches_the_measured_instrument() {
    // Slider position against measured seconds, from a real Juno-60. The
    // taper used to be linear, which put the middle of the decay slider at
    // 6 s where the instrument gives 1.
    for (slider, want) in [(0.0, 0.001), (0.25, 0.03), (0.5, 0.24), (0.75, 0.65), (1.0, 3.25)] {
        let got = attack_seconds(slider);
        assert!(got > want * 0.4 && got < want * 2.5,
                "attack at {slider}: {got:.3} s, instrument {want} s");
    }
    for (slider, want) in
        [(0.0, 0.002), (0.25, 0.096), (0.5, 0.984), (0.75, 4.449), (1.0, 19.783)]
    {
        let got = decay_seconds(slider);
        assert!(got > want * 0.4 && got < want * 2.5,
                "decay at {slider}: {got:.3} s, instrument {want} s");
    }
}

#[test]
fn the_envelope_segments_are_curved_like_a_capacitor() {
    // Measured on the instrument: the attack is 62% of the way up at the
    // half-way point, not 50%, and the decay is at 15%.
    let mut e = JunoEnvelope::new(44100.0);
    e.set_times(2.0, 100.0, 100.0);
    e.sustain = 1.0;
    e.trigger();
    let mut level = 0.0;
    for _ in 0..44100 { level = e.tick(); }
    assert!((level - 0.632).abs() < 0.02, "attack half way: {level:.3}");

    let mut e = JunoEnvelope::new(44100.0);
    e.set_times(0.001, 2.0, 100.0);
    e.sustain = 0.0;
    e.level = 1.0;
    e.enter_decay();
    let mut level = 1.0;
    for _ in 0..44100 { level = e.tick(); }
    assert!((level - 0.148).abs() < 0.02, "decay half way: {level:.3}");
}

#[test]
fn the_gate_switch_replaces_the_envelope_without_clicking() {
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    s.set_parameter(P_VCA_MODE, knob_for(1, 2));
    s.set_parameter(P_ATTACK, 1.0); // a slow envelope the gate must ignore
    let out = process_buffers(&mut s, &[note_on(60, 100, 0)], 8);
    // Open inside the gate's 3 ms, and no step at the note-on. The window
    // has to sit inside that ramp to say anything: the gate is 3.5 time
    // constants wide, so it is already past half way after 0.7 ms.
    assert!(out[0].abs() < 0.01, "gate stepped on at the note-on: {}", out[0]);
    assert!(peak(&out[..8]) < 0.25 * peak(&out[400..]), "gate did not ramp");
    assert!(peak(&out[400..]) > 0.01, "gate never opened");
}

// ── LFO ──

#[test]
fn the_lfo_delay_holds_then_fades() {
    // Measured on the instrument as two stages, not one: silence, then a
    // fade. At the top of the slider that is 2.79 s before anything is
    // audible and another second to full depth.
    let (hold, fade) = lfo_delay_times(1.0);
    assert!((hold - 2.786).abs() < 1e-6 && (fade - 1.0).abs() < 1e-6);
    let (hold, fade) = lfo_delay_times(0.0);
    assert_eq!((hold, fade), (0.0, 0.0));

    let mut lfo = JunoLfo::new();
    lfo.rate = 5.0;
    lfo.hold = 0.5;
    lfo.fade = 0.5;
    lfo.trigger_delay();
    let mut silent = 0.0f64;
    for _ in 0..22050 { silent = silent.max(lfo.tick(44100.0).abs()); }
    assert!(silent < 1e-9, "the LFO was audible during the hold: {silent}");
    let mut faded = 0.0f64;
    for _ in 0..22050 { faded = faded.max(lfo.tick(44100.0).abs()); }
    assert!(faded > 0.9, "the LFO did not reach full depth: {faded}");
}

#[test]
fn the_lfo_delay_does_not_restart_mid_chord() {
    // The delay runs from the gate going high. A note added to a held
    // chord used to reset it, which restarted the vibrato under the notes
    // already sounding.
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    s.set_parameter(P_LFO_DELAY, 1.0);
    process_buffers(&mut s, &[note_on(60, 100, 0)], 200);
    let before = s.lfo.elapsed;
    process_buffers(&mut s, &[note_on(64, 100, 0)], 1);
    assert!(s.lfo.elapsed > before, "the second key restarted the delay");
    process_buffers(&mut s, &[note_off(60, 0), note_off(64, 1)], 400);
    process_buffers(&mut s, &[note_on(67, 100, 0)], 1);
    assert!(s.lfo.elapsed < before, "a fresh phrase did not restart the delay");
}

// ── Chorus ──

#[test]
fn the_chorus_runs_at_the_measured_rates() {
    // 0.513 Hz, 0.863 Hz, and 9.75 Hz with both switches down, measured on
    // a Juno-60. The third mode's sweep used to be scaled to 8% of its
    // range, which left it 12 dB shallower than the instrument.
    let sr = 44100.0;
    for (mode, want_rate, want_sweep_ms) in [(1u8, 0.513, 3.69), (2, 0.863, 3.69), (3, 9.75, 0.4)] {
        let mut c = BbdChorus::new(sr);
        let mut wraps = Vec::new();
        let mut previous = c.lfo_phase;
        for i in 0..(sr as usize * 4) {
            c.process(0.0, mode, sr);
            if c.lfo_phase < previous { wraps.push(i); }
            previous = c.lfo_phase;
        }
        let period = (wraps[wraps.len() - 1] - wraps[0]) as f64 / (wraps.len() - 1) as f64;
        let measured = sr / period;
        assert!((measured - want_rate).abs() < 0.01, "mode {mode}: {measured:.3} Hz");
        let (_, min_d, max_d, _) = chorus_mode(mode);
        let sweep = (max_d - min_d) * 1000.0;
        assert!((sweep - want_sweep_ms).abs() < 0.01, "mode {mode}: {sweep:.2} ms sweep");
    }
}

// ── The guard on the sound ──

/// Every factory patch played through one fixed phrase, hashed: FNV-1a
/// over the exact bits of every output sample, both channels.
///
/// The phrase has no pitch bend and no mod wheel on purpose. It is the
/// proof that work done around this instrument — the code shared with the
/// Juno-106, and the speed-ups — leaves what an ordinary note sounds like
/// untouched to the bit, so it has to keep meaning that after the bender
/// arrives.
fn every_patch_fingerprint() -> u64 {
    const RATE: f64 = 48_000.0;
    const BLOCK: usize = 128;
    // (seconds, status, key, velocity): a low note, a chord over it, a
    // release mid-block, a short note after, and a tail.
    const PHRASE: &[(f64, u8, u8, u8)] = &[
        (0.000, 0x90, 48, 100),
        (0.150, 0x90, 60, 40),
        (0.150, 0x90, 64, 80),
        (0.150, 0x90, 67, 127),
        (0.403, 0x80, 48, 0),
        (0.500, 0x80, 60, 0),
        (0.501, 0x80, 64, 0),
        (0.502, 0x80, 67, 0),
        (0.600, 0x90, 72, 90),
        (0.700, 0x80, 72, 0),
    ];
    let total = (0.9 * RATE) as usize;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for pi in 0..PATCH_COUNT {
        let mut s = Juno60Synth::new();
        s.init(RATE, BLOCK);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
        let mut start = 0;
        while start < total {
            let n = BLOCK.min(total - start);
            let events: Vec<MidiEvent> = PHRASE
                .iter()
                .map(|&(at, status, data1, data2)| ((at * RATE) as usize, status, data1, data2))
                .filter(|&(frame, ..)| (start..start + n).contains(&frame))
                .map(|(frame, status, data1, data2)| MidiEvent {
                    sample_offset: (frame - start) as u32,
                    status,
                    data1,
                    data2,
                })
                .collect();
            s.process(&[], &mut [&mut left[..n], &mut right[..n]], &events);
            for sample in left[..n].iter().chain(&right[..n]) {
                for byte in sample.to_bits().to_le_bytes() {
                    hash ^= u64::from(byte);
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
            }
            start += n;
        }
    }
    hash
}

/// The constant is the hash this phrase gave on the owner's Mac before
/// the Juno-60's code was split up to share its parts with the Juno-106.
/// macOS only: `sin`, `exp` and `powf` are not correctly rounded and their
/// last bits differ between platforms' maths libraries, so the same code
/// hashes differently elsewhere. The fingerprint example's `check` is the
/// cross-platform before-and-after proof; this is the one that runs with
/// every test pass.
#[cfg(target_os = "macos")]
#[test]
fn juno60_renders_are_unchanged() {
    assert_eq!(every_patch_fingerprint(), 0x8e7e_729b_fe08_bf3a, "a Juno-60 patch sounds different");
}

// ── The bender ──

/// The frequency of a held note, by its zero crossings once it has settled.
fn held_pitch(s: &mut Juno60Synth, wheels: &[MidiEvent]) -> f64 {
    let out = process_buffers(s, &[&[note_on(69, 100, 0)], wheels].concat(), 1400);
    let tail = &out[out.len() / 2..];
    let ups: Vec<usize> = (1..tail.len()).filter(|&i| tail[i - 1] <= 0.0 && tail[i] > 0.0).collect();
    (ups.len() - 1) as f64 * 44100.0 / (ups[ups.len() - 1] - ups[0]) as f64
}

#[test]
fn the_pitch_wheel_bends_a_whole_tone_and_the_mod_wheel_brings_in_vibrato() {
    let plain = |s: &mut Juno60Synth| {
        s.init(44100.0, 64);
        s.set_parameter(P_CHORUS, knob_for(0, 4));
        s.set_parameter(P_DCO_LFO, 0.0);
        s.set_parameter(P_VCF_LFO, 0.0);
    };
    let mut rest = Juno60Synth::new();
    plain(&mut rest);
    assert!((held_pitch(&mut rest, &[]) - 440.0).abs() < 0.5);
    let mut bent = Juno60Synth::new();
    plain(&mut bent);
    let up = MidiEvent { sample_offset: 0, status: 0xE0, data1: 127, data2: 127 };
    let want = 440.0 * 2f64.powf(2.0 * (8191.0 / 8192.0) / 12.0);
    assert!((held_pitch(&mut bent, &[up]) - want).abs() < 0.5, "a full bend up is not a whole tone");
    // The wheel at the top swings the pitch with the LFO, ±50 cents; at
    // rest it does not swing at all.
    let swing = |wheels: &[MidiEvent]| {
        let mut s = Juno60Synth::new();
        plain(&mut s);
        let out = process_buffers(&mut s, &[&[note_on(69, 100, 0)], wheels].concat(), 1400);
        let tail = &out[out.len() / 2..];
        // Each rising crossing placed between its two samples, so a period
        // is not rounded to a whole sample (100 or 101 at 440 Hz, 17 cents).
        let ups: Vec<f64> = (1..tail.len())
            .filter(|&i| tail[i - 1] <= 0.0 && tail[i] > 0.0)
            .map(|i| (i - 1) as f64 + f64::from(tail[i - 1] / (tail[i - 1] - tail[i])))
            .collect();
        let periods: Vec<f64> = ups.windows(2).map(|w| w[1] - w[0]).collect();
        let (short, long) = periods.iter().fold((f64::MAX, 0.0f64), |(s, l), &p| (s.min(p), l.max(p)));
        1200.0 * (long / short).log2()
    };
    assert!(swing(&[]) < 10.0, "vibrato with the wheel at rest: {:.0} cents", swing(&[]));
    let full = swing(&[cc(1, 127, 0)]);
    assert!((60.0..130.0).contains(&full), "the wheel at the top swings {full:.0} cents, not about 100");
    let mut s = Juno60Synth::new();
    plain(&mut s);
    process_buffers(&mut s, &[cc(1, 127, 0)], 1);
    s.reset();
    assert_eq!(s.bender, Bender::default(), "a reset leaves the lever where nobody holds it");
}

// ── Level ──

#[test]
fn no_setting_of_the_new_controls_reaches_full_scale() {
    // The controls that were added are the ones that can add level: noise
    // and the sub are faders now rather than switches, and resonance is
    // reachable from the panel on every patch. Six voices, every source
    // up, the filter wide open and ringing.
    let mut s = Juno60Synth::new();
    s.init(44100.0, 64);
    s.set_parameter(P_SAW, knob_for(1, 2));
    s.set_parameter(P_PULSE, knob_for(1, 2));
    s.set_parameter(P_SUB, 1.0);
    s.set_parameter(P_NOISE, 1.0);
    s.set_parameter(P_CUTOFF, 1.0);
    s.set_parameter(P_RESO, 1.0);
    s.set_parameter(P_ENV_MOD, 1.0);
    s.set_parameter(P_HPF, knob_for(0, 4));
    s.set_parameter(P_LEVEL, 1.0);
    s.set_parameter(P_ATTACK, 0.0);
    s.set_parameter(P_SUSTAIN, 1.0);
    s.set_parameter(P_CHORUS, knob_for(3, 4));
    let events: Vec<MidiEvent> = [36, 43, 48, 55, 60, 64, 67, 72]
        .iter()
        .map(|&n| note_on(n, 127, 0))
        .collect();
    let out = process_buffers(&mut s, &events, 400);
    assert!(out.iter().all(|v| v.is_finite()), "not finite");
    assert!(peak(&out) < 1.0, "peak {} is at full scale", peak(&out));
}
