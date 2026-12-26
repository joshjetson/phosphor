//! The instrument played: sound, silence, every patch, the MIDI it takes.

use super::*;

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

/// No factory patch leaves the instrument off centre: a held chord's mean
/// over the second it sustains, against the loudest the patch gets, as
/// the 106's test measures it. Before the pulse was coupled into the
/// filter, 31 of the 56 carried an offset, the worst of them over half
/// their own peak.
#[test]
fn no_factory_patch_carries_an_offset() {
    let chord = [48, 55, 60, 64, 67].map(|note| note_on(note, 100, 0));
    for (pi, label) in PATCH_LABELS.iter().enumerate() {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_PATCH, patch_knob(pi));
        let out = process_buffers(&mut s, &chord, 1030);
        let held = &out[22_050..];
        let mean = held.iter().map(|&v| f64::from(v)).sum::<f64>() / held.len() as f64;
        assert!(mean.abs() <= 0.05 * f64::from(peak(&out)), "{label}: held {mean:.4} off centre, peak {}", peak(&out));
    }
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
