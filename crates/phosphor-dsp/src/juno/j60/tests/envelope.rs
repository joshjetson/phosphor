//! The RC envelope and the VCA gate.

use super::*;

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
