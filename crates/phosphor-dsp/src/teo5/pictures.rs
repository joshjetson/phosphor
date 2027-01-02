//! The panel's pictures.
//!
//! The six every pictured instrument answers — see `synth::shapes`. Read
//! through the same functions the voice reads the panel with, with the
//! modulation matrix at rest and the vintage knob's spread left out: the
//! spread is a different offset on each of the five voices, so no one picture
//! could be all of them, and the program's own settings are what it shows.

use super::*;
use crate::synth::{svf_db, Attack, EnvCurve, EnvShape, Fall, LfoPicture, Wave};

/// The curve both envelopes run — see [`ATTACK_AIM`].
const ENV_CURVE: EnvCurve = EnvCurve {
    attack: Attack::Charge { aim: ATTACK_AIM, constants: ATTACK_CONSTANTS },
    decay: Fall { constants: ENV_CONSTANTS, undershoot: ENV_UNDERSHOOT },
    release: Fall { constants: ENV_CONSTANTS, undershoot: ENV_UNDERSHOOT },
};

/// The envelope that sweeps the cutoff: envelope 1 in the first routing,
/// envelope 2 in the other two, where envelope 1 has gone to the matrix.
/// Drawn at full height; the amount knob scales it, and in the first routing
/// can turn it upside down.
#[must_use]
pub fn filter_env(params: &[f32]) -> EnvShape {
    env_shape(params, filter_env_knobs(params))
}

/// What the amplifier follows: envelope 2, except in the third routing,
/// where it is a gate that opens and closes at [`GATE_HZ`].
#[must_use]
pub fn amp_env(params: &[f32]) -> EnvShape {
    if amp_gated(params) {
        return gate_shape();
    }
    env_shape(params, ENV2_KNOBS)
}

/// The knobs of the envelope the routing sends to the cutoff.
fn filter_env_knobs(params: &[f32]) -> [usize; 5] {
    if step_of(params, P_ENV_ROUTE) == 0 { ENV1_KNOBS } else { ENV2_KNOBS }
}

/// Whether the routing has the amplifier on the gate rather than an
/// envelope.
fn amp_gated(params: &[f32]) -> bool {
    step_of(params, P_ENV_ROUTE) == 2
}

/// Where the cutoff knob puts the corner, for a note at middle C — the pivot
/// of the keyboard tracking — with the envelope and the LFOs at rest.
#[must_use]
pub fn filter_corner_hz(params: &[f32]) -> f64 {
    raw::note_hz(raw::cutoff_note(knob(params, P_CUTOFF))).clamp(CUTOFF_MIN_HZ, CUTOFF_MAX_HZ)
}

/// The controls behind the pictures: each envelope picture's are the
/// envelope the routing sends there, and the third routing's gate has none.
/// The delay knob is left out: the picture's four handles are attack to
/// release.
#[must_use]
pub fn picture_controls(params: &[f32]) -> crate::synth::PictureControls {
    let env = |[_delay, a, d, s, r]: [usize; 5]| crate::synth::PictureControls::adsr([a, d, s, r]);
    crate::synth::PictureControls {
        cutoff: Some(P_CUTOFF),
        resonance: Some(P_RESONANCE),
        filter_env: env(filter_env_knobs(params)),
        amp_env: if amp_gated(params) { [None; 4] } else { env(ENV2_KNOBS) },
    }
}

/// The state-variable filter's response at `hz`, with the panel's cutoff,
/// resonance, state and band-pass switch: the exact closed form every SVF
/// is drawn by ([`svf_db`]), the state knob mixing the three outputs by the
/// voice's own weights. Nothing else filters a voice: the drive stage's DC
/// blocker only runs with the overdrive up, after the voices are summed.
#[must_use]
pub fn filter_db(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    let corner = filter_corner_hz(params).min(cutoff_ceiling_hz(sample_rate));
    let damp = 1.0 / resonance_q(raw::resonance(knob(params, P_RESONANCE)));
    let mix = morph(raw::state(knob(params, P_STATE)), flag(params, P_BANDPASS));
    svf_db(hz, raw::tpt_g(corner, sample_rate), damp, mix, sample_rate)
}

/// LFO 1, the global one, at its knob's rate or the tempo's.
///
/// The four positive shapes run 0..1 in the voice rather than −1..1, so a
/// trill goes up from the note, and the picture draws them so. The slew
/// knob's rounding is not drawn.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> LfoPicture {
    let wave = match step_of(params, P_L1_SHAPE) {
        1 => Wave::SawUp,
        2 => Wave::SawDown,
        3 => Wave::Square,
        4 => Wave::SampleHold,
        _ => Wave::Triangle,
    };
    let picture = LfoPicture::free(wave, lfo_rate(params, [P_L1_FREQ, P_L1_SYNC, P_L1_DIV]));
    if wave == Wave::Triangle { picture } else { picture.unipolar() }
}

/// One envelope's five knobs as the voice times them, its own delay floor
/// applied.
fn env_shape(params: &[f32], at: [usize; 5]) -> EnvShape {
    let t = env_times(&env_knobs(params, at), &[0.0; 5], 0, 1.0);
    EnvShape {
        delay: delay_seconds(t.delay),
        attack: t.attack,
        hold: 0.0,
        decay: t.decay,
        sustain: t.sustain,
        release: t.release,
        curve: ENV_CURVE,
    }
}

/// How many time constants of the gate's one-pole the picture draws before
/// calling it open or shut: `ln 1000`, which is within a thousandth of the
/// end. The one-pole itself never quite arrives.
const GATE_CONSTANTS: f64 = 6.907_755_278_982_137;

/// The third routing's gate as an envelope: a one-pole charging straight
/// at 1.0 and discharging straight at 0, with nothing past either target.
fn gate_shape() -> EnvShape {
    let seconds = GATE_CONSTANTS / (TAU * GATE_HZ);
    EnvShape {
        delay: 0.0,
        attack: seconds,
        hold: 0.0,
        decay: 0.0,
        sustain: 1.0,
        release: seconds,
        curve: EnvCurve {
            attack: Attack::Charge { aim: 1.0, constants: GATE_CONSTANTS },
            decay: Fall { constants: GATE_CONSTANTS, undershoot: 0.0 },
            release: Fall { constants: GATE_CONSTANTS, undershoot: 0.0 },
        },
    }
}

/// The pictures against the code they picture. The pieces are driven on
/// their own — one envelope, one filter, one LFO — rather than through a
/// voice, so nothing per-voice (the vintage spread, the free-running
/// oscillators, the random sources) is in the measurement to begin with.
#[cfg(test)]
mod tests {
    use super::*;

    /// A panel with every knob where the defaults leave it, then `changes`.
    fn panel(changes: &[(usize, f32)]) -> [f32; PARAM_COUNT] {
        let mut params = param_defaults();
        for &(index, value) in changes {
            params[index] = value;
        }
        params
    }

    /// The knob position whose envelope law lands nearest `seconds`.
    fn env_knob(seconds: f64) -> f32 {
        (0..=255)
            .map(|i| i as f32 / 255.0)
            .min_by(|a, b| {
                let at = |v: f32| (raw::env_seconds(f64::from(v) * 255.0) - seconds).abs();
                at(*a).total_cmp(&at(*b))
            })
            .unwrap()
    }

    /// The drawn envelope against the running one, sample by sample, for
    /// both envelopes and all three routings: through a delay, held into
    /// the sustain and let go, let go in the middle of the attack, and with
    /// the sustain at zero.
    #[test]
    fn the_drawn_envelopes_are_the_running_envelopes() {
        let sr = 48_000.0;
        let cases = [
            // (delay, attack, decay, sustain, release, gate seconds)
            (0.0, 0.05, 0.3, 0.6, 0.4, 0.6),
            (0.2, 0.1, 0.2, 0.4, 0.3, 0.7),
            (0.0, 0.4, 0.2, 0.5, 0.2, 0.15),
            (0.05, 0.01, 0.25, 0.0, 0.1, 0.5),
        ];
        for route in 0..ENV_ROUTES.len() {
            for &(delay, attack, decay, sustain, release, gate) in &cases {
                let route_knob = knob_for(route, ENV_ROUTES.len());
                // Envelope 1 and envelope 2 set differently, so a picture
                // that read the wrong one could not pass.
                let params = panel(&[
                    (P_ENV_ROUTE, route_knob),
                    (P_E1_DELAY, env_knob(delay)),
                    (P_E1_ATTACK, env_knob(attack)),
                    (P_E1_DECAY, env_knob(decay)),
                    (P_E1_SUSTAIN, sustain as f32),
                    (P_E1_RELEASE, env_knob(release)),
                    (P_E2_DELAY, 0.0),
                    (P_E2_ATTACK, env_knob(attack * 0.5)),
                    (P_E2_DECAY, env_knob(decay * 2.0)),
                    (P_E2_SUSTAIN, (1.0 - sustain) as f32 * 0.8),
                    (P_E2_RELEASE, env_knob(release * 1.5)),
                ]);
                let p = Panel::read(&params, sr);
                let running = |k: &EnvKnobs| {
                    let mut env = Envelope::new(sr);
                    env.set_times(env_times(k, &[0.0; 5], 0, 1.0));
                    env
                };
                let (filter, amp) = if route == 0 { (&p.e1, &p.e2) } else { (&p.e2, &p.e2) };
                let gate_n = (gate * sr) as usize;
                for (mut env, shape, what) in [
                    (running(filter), filter_env(&params), "filter"),
                    (running(amp), amp_env(&params), "amp"),
                ] {
                    // The third routing's amplifier is the voice's gate, a
                    // one-pole on the key rather than an envelope.
                    let gated = what == "amp" && route == 2;
                    let gate_rate = raw::one_pole(GATE_HZ, sr);
                    let mut gate_level = 0.0;
                    env.trigger(true);
                    let end = gate_n + ((shape.release + 0.05) * sr) as usize;
                    for i in 0..end {
                        if i == gate_n {
                            env.release_env();
                        }
                        let level = if gated {
                            gate_level += gate_rate * (f64::from(u8::from(i < gate_n)) - gate_level);
                            gate_level
                        } else {
                            env.tick()
                        };
                        let drawn = shape.level(gate_n as f64 / sr, (i + 1) as f64 / sr);
                        assert!(
                            (level - drawn).abs() < 0.01,
                            "route {route} {what}, case {delay}/{attack}/{decay}/{sustain}/{release}, sample {i}: running {level}, drawn {drawn}"
                        );
                    }
                }
            }
        }
    }

    /// The drawn response against the filter itself, fed a sine small
    /// enough to stay clear of its state clamps: low pass, high pass, the
    /// notch and points between, with band pass and without, the resonance
    /// low and high.
    #[test]
    fn the_drawn_filter_is_the_running_filter() {
        let sr = 48_000.0;
        // A cutoff knob that lands the corner near 1 kHz.
        let cutoff = (1_000.0f64.log2() - raw::note_hz(0.0).log2()) * 12.0;
        let cutoff = ((cutoff - raw::CUTOFF_LOW_NOTE) * 8.0 / CUTOFF_BYTES.2) as f32;
        for (state, bandpass, resonance) in [
            (0.0f32, false, 0.0f32),
            (0.0, false, 1.0),
            (1.0, false, 0.6),
            (0.5, false, 0.3),
            (0.3, false, 0.8),
            (0.5, true, 0.8),
            (0.25, true, 0.5),
            (0.8, true, 0.2),
        ] {
            let params = panel(&[
                (P_CUTOFF, cutoff),
                (P_RESONANCE, resonance),
                (P_STATE, state),
                (P_BANDPASS, if bandpass { 0.75 } else { 0.25 }),
            ]);
            let p = Panel::read(&params, sr);
            let corner = raw::note_hz(p.cutoff_note).clamp(CUTOFF_MIN_HZ, cutoff_ceiling_hz(sr));
            assert!((corner - filter_corner_hz(&params)).abs() < 1e-9);
            for hz in [60.0, 300.0, 700.0, 1_000.0, 1_400.0, 2_500.0, 6_000.0, 15_000.0] {
                let mut svf = Svf::new();
                let amp = 1e-4;
                let total = (sr * 0.5) as usize;
                // The level of the second half by correlation with the input
                // sine and its quadrature rather than by its largest sample:
                // at a few samples a cycle the largest sample can miss the
                // crest by most of a decibel.
                let (mut i_sum, mut q_sum) = (0.0f64, 0.0f64);
                for i in 0..total {
                    let angle = TAU * hz * i as f64 / sr;
                    let x = amp * angle.sin();
                    let y = svf.process(x, corner, resonance_q(p.resonance), p.state, p.bandpass, sr);
                    if i >= total / 2 {
                        i_sum += y * angle.sin();
                        q_sum += y * angle.cos();
                    }
                }
                let level = 2.0 * i_sum.hypot(q_sum) / (total - total / 2) as f64;
                let measured = 20.0 * (level / amp).log10();
                let drawn = filter_db(&params, hz, sr);
                if drawn < -50.0 {
                    assert!(measured < -45.0, "state {state} bp {bandpass} res {resonance} at {hz} Hz: measured {measured:.2}");
                    continue;
                }
                assert!(
                    (measured - drawn).abs() < 0.3,
                    "state {state} bp {bandpass} res {resonance} at {hz} Hz: measured {measured:.2}, drawn {drawn:.2}"
                );
            }
        }
    }

    /// The drawn LFO against LFO 1's own code at the panel's rate, passing
    /// over the samples either side of a jump, where the running edge is
    /// band-limited and the drawn one is not. The four positive shapes run
    /// 0..1 where the picture runs −1..1.
    #[test]
    fn the_drawn_lfo_is_the_running_lfo() {
        let sr = 2_000.0;
        for (shape, sync) in [(0usize, false), (1, false), (2, true), (3, false)] {
            let params = panel(&[
                (P_L1_SHAPE, knob_for(shape, LFO_SHAPES.len())),
                (P_L1_FREQ, 0.45),
                (P_L1_SYNC, if sync { 0.75 } else { 0.25 }),
                (P_L1_SLEW, 0.0),
            ]);
            let picture = lfo_picture(&params);
            let p = Panel::read(&params, sr);
            assert!((picture.hz - p.lfo1.hz).abs() < 1e-12, "shape {shape}: rate");
            let mut lfo = Lfo::new(1);
            let dt = picture.hz / sr;
            for i in 0..(4.0 * sr) as usize {
                let running = lfo.tick(p.lfo1.hz, sr, p.lfo1.shape, p.lfo1.slew);
                let t = (i + 1) as f64 / sr;
                let phase = (t * picture.hz).fract();
                let near = |edge: f64| (phase - edge).abs() < 2.0 * dt;
                if shape != 0 && (near(0.0) || near(1.0) || (shape == 3 && near(0.5))) {
                    continue;
                }
                let drawn = picture.level(t);
                assert!((running - drawn).abs() < 0.01, "shape {shape} sample {i}: running {running}, drawn {drawn}");
            }
        }
    }
}
