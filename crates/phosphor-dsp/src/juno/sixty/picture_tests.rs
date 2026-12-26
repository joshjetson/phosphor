use super::*;

/// A slider position whose taper lands nearest `target`.
fn slider_for(target: f64, taper: fn(f64) -> f64) -> f32 {
    (0..=10_000)
        .map(|i| i as f32 / 10_000.0)
        .min_by(|a, b| (taper(f64::from(*a)) - target).abs().total_cmp(&(taper(f64::from(*b)) - target).abs()))
        .unwrap()
}

/// The drawn envelope against the voice's own, sample by sample, held
/// through the decay and let go.
#[test]
fn the_drawn_envelope_is_the_running_envelope() {
    let sr = 48_000.0;
    let mut params = PARAM_DEFAULTS;
    params[P_ATTACK] = slider_for(0.05, attack_seconds);
    params[P_DECAY] = slider_for(0.3, decay_seconds);
    params[P_SUSTAIN] = 0.6;
    params[P_RELEASE] = slider_for(0.4, decay_seconds);
    let shape = filter_env(&params);
    let mut env = JunoEnvelope::new(sr);
    env.sustain = shape.sustain;
    env.set_times(shape.attack, shape.decay, shape.release);
    env.trigger();
    let gate_n = (0.5 * sr) as usize;
    for i in 0..((0.5 + shape.release + 0.1) * sr) as usize {
        if i == gate_n {
            env.release_env();
        }
        let running = env.tick();
        let drawn = shape.level(gate_n as f64 / sr, (i + 1) as f64 / sr);
        assert!((running - drawn).abs() < 0.01, "sample {i}: running {running}, drawn {drawn}");
    }
}

/// The drawn response against the voice's high-pass and ladder fed a
/// sine small enough that the saturators are unity: within a fraction of
/// a decibel either side of both corners, with and without resonance.
#[test]
fn the_drawn_filter_is_the_running_filter() {
    let sr = 48_000.0;
    for (hpf, resonance) in [(0u8, 0.0f32), (2, 0.5), (3, 0.8)] {
        let mut params = PARAM_DEFAULTS;
        params[P_CUTOFF] = 0.6;
        params[P_RESO] = resonance;
        params[P_HPF] = knob_for(usize::from(hpf), 4);
        for hz in [80.0, 300.0, 700.0, 1_000.0, 2_500.0, 6_000.0] {
            let (mut hp, mut lp) = (JunoHpf::new(), JunoFilter::new());
            let amp = 1e-4;
            let total = (sr * 0.5) as usize;
            let mut peak = 0.0f64;
            for i in 0..total {
                let x = amp * (std::f64::consts::TAU * hz * i as f64 / sr).sin();
                let y = lp.process(hp.process(x, hpf, sr), f64::from(params[P_CUTOFF]), f64::from(resonance), sr);
                if i > total / 2 {
                    peak = peak.max(y.abs());
                }
            }
            let measured = 20.0 * (peak / amp).log10();
            let drawn = filter_db(&params, hz, sr);
            // Down past the bottom of any picture's window the sine is
            // at the noise of the measurement, not the filter.
            if drawn < -50.0 {
                assert!(measured < -45.0, "hpf {hpf} res {resonance} at {hz} Hz: measured {measured:.2}");
                continue;
            }
            assert!((measured - drawn).abs() < 0.3, "hpf {hpf} res {resonance} at {hz} Hz: measured {measured:.2}, drawn {drawn:.2}");
        }
    }
}

/// The drawn LFO against the running one: silent through the hold,
/// fading in, then the triangle at the slider's rate.
#[test]
fn the_drawn_lfo_is_the_running_lfo() {
    let sr = 2_000.0;
    let mut params = PARAM_DEFAULTS;
    params[P_LFO_DELAY] = 0.6;
    params[P_LFO_RATE] = 0.5;
    let picture = lfo_picture(&params);
    let mut lfo = JunoLfo::new();
    lfo.rate = picture.hz;
    lfo.hold = picture.hold;
    lfo.fade = picture.fade;
    lfo.trigger_delay();
    for i in 0..(4.0 * sr) as usize {
        let running = lfo.tick(sr);
        let drawn = picture.level((i + 1) as f64 / sr);
        assert!((running - drawn).abs() < 0.01, "sample {i}: running {running}, drawn {drawn}");
    }
}
