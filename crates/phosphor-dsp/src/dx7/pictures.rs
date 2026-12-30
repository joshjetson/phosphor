//! The panel's pictures.
//!
//! The DX7 draws what its patches are made of rather than the five the
//! subtractive instruments share: the algorithm, one operator's envelope and
//! the LFO. All three belong to the voice the bank and patch knobs select;
//! the panel's own envelope knobs act on top of it, exactly as they do when
//! a key goes down.

use super::*;
use crate::synth::{LfoPicture, Wave};

/// The voice the two selectors point at.
fn selected_voice(params: &[f32]) -> &'static PatchPreset {
    &presets()[selected_index(params)]
}

/// The selected voice's algorithm, 0-based: 0 is the manual's algorithm 1.
#[must_use]
pub fn algorithm_of(params: &[f32]) -> usize {
    usize::from(selected_voice(params).algorithm) - 1
}

/// One algorithm as a diagram needs it. Operators are 0-based throughout, 0
/// being OP1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlgorithmPicture {
    /// Which operators are heard: the bottom row of the manual's diagram.
    pub carriers: [bool; NUM_OPERATORS],
    /// `modulates[a][b]`: operator `a` modulates operator `b`. The feedback
    /// path is one of these links — an operator modulating itself, or in
    /// algorithms 4 and 6 the line from the bottom of a stack back up to
    /// OP6 at its top.
    pub modulates: [[bool; NUM_OPERATORS]; NUM_OPERATORS],
    /// The operator the feedback bends, where the manual draws its loop.
    pub feedback: usize,
}

/// Algorithm `index` (0-based) read from the table the voice plays; past
/// the end reads as the last.
#[must_use]
pub fn algorithm_picture(index: usize) -> AlgorithmPicture {
    let def = algorithm(index.min(31) as u8 + 1);
    let mut picture = AlgorithmPicture {
        carriers: [false; NUM_OPERATORS],
        modulates: [[false; NUM_OPERATORS]; NUM_OPERATORS],
        feedback: def.feedback_dst,
    };
    for &op in def.carriers {
        picture.carriers[op] = true;
    }
    for (from, targets) in def.modulates.iter().enumerate() {
        for &to in *targets {
            picture.modulates[from][to] = true;
        }
    }
    picture.modulates[def.feedback_src][def.feedback_dst] = true;
    picture
}

/// The level of operator `op`'s envelope (0-based), 0..1, `t` seconds after
/// a key went down and held for `gate` seconds.
///
/// Drawn at middle C, through the voice's transpose, so the keyboard rate
/// scaling is what that key gets. Velocity is not in it: on the DX7 velocity
/// moves an operator's output level, not its envelope. The envelope's own
/// output, so a level of 99 is 1.0 whatever the operator's output level.
///
/// Solved rather than stepped. A falling segment is a straight line in
/// decibels; a rising one climbs at its rate times the number of
/// seventeenths of the range left to climb, which is a straight line within
/// each seventeenth, so at most seventeen pieces. Cheap enough to call once
/// for every column of a picture, every frame.
#[must_use]
pub fn op_env_level(params: &[f32], op: usize, gate: f64, t: f64) -> f64 {
    if t < 0.0 {
        return 0.0;
    }
    let env = op_envelope(params, op);
    let atten = if t <= gate {
        held_atten(&env, t)
    } else {
        released_atten(&env, held_atten(&env, gate), t - gate).0
    };
    atten_to_gain(atten)
}

/// The longest a picture of operator `op`'s envelope need be, in seconds:
/// the three key-down stages from silence to the sustain, then the release
/// from the sustain to where it stops. Capped at twenty seconds.
#[must_use]
pub fn op_env_span(params: &[f32], op: usize) -> f64 {
    let env = op_envelope(params, op);
    let (sustain, held) = run_held(&env, f64::INFINITY);
    let (_, released) = released_atten(&env, sustain, f64::INFINITY);
    (held + released).min(OP_ENV_SPAN_MAX)
}

/// The slowest rates run for minutes — a rate of 0 falls under three tenths
/// of a decibel a second — and a picture that wide is a flat line.
const OP_ENV_SPAN_MAX: f64 = 20.0;

/// The LFO as the selected voice sets it: speed, shape and delay.
///
/// The delay is a hold then a straight ramp, as the running one is. The
/// phase is the picture's own: with key sync on, a key-down parks the LFO
/// half a cycle in, which puts the two saws exactly where the picture draws
/// them but starts the triangle, the square and the sine upside down from
/// the picture; with key sync off the phase is wherever the LFO has run to.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> LfoPicture {
    let lfo = selected_voice(params).lfo;
    let wave = match lfo.waveform {
        LfoWave::Triangle => Wave::Triangle,
        LfoWave::SawDown => Wave::SawDown,
        LfoWave::SawUp => Wave::SawUp,
        LfoWave::Square => Wave::Square,
        LfoWave::Sine => Wave::Sine,
        LfoWave::SampleHold => Wave::SampleHold,
    };
    // Each stage of the ramp is half its accumulator.
    let stage = |rate: i32| f64::from(LFO_HALF) / (LFO_DELAY_UNIT * f64::from(rate));
    let (hold, fade) =
        lfo.delay_rates().map_or((0.0, 0.0), |(first, second)| (stage(first), stage(second)));
    let picture = LfoPicture::delayed(wave, lfo.hz(), hold, fade);
    // Key sync parks the LFO half a cycle in, which the saws' own phase
    // already allows for and which turns the other three over.
    match wave {
        Wave::Triangle | Wave::Square | Wave::Sine if lfo.sync => picture.starting_at(0.5),
        _ => picture,
    }
}

/// Operator `op`'s envelope configured for middle C, at a sample rate of one,
/// so its per-sample slopes are per second.
fn op_envelope(params: &[f32], op: usize) -> DxEnvelope {
    let voice = selected_voice(params);
    let op = op.min(NUM_OPERATORS - 1);
    let carrier = algorithm(voice.algorithm).carriers.contains(&op);
    let mut env = DxEnvelope::new(1.0);
    env.configure(&voice.ops[op], voice.sounding(60), &EnvKnobs::read(params), carrier);
    env
}

/// The attenuation `t` seconds into the key-down stages.
fn held_atten(env: &DxEnvelope, t: f64) -> f64 {
    run_held(env, t).0
}

/// The key-down stages run for up to `time` seconds from silence: where they
/// leave the level, and how much of the time they took to get there. The
/// attack starts from the jump a key-down makes, as the running one does.
fn run_held(env: &DxEnvelope, time: f64) -> (f64, f64) {
    // An attack aimed below the jump lands on its target on its first step.
    let mut atten = SILENCE_DB;
    if env.target_db[0] < atten {
        atten = ATTACK_JUMP_DB.max(env.target_db[0]);
    }
    let mut used = 0.0;
    for slot in 0..3 {
        let (next, took) = segment(env.step_db[slot], atten, env.target_db[slot], time - used);
        atten = next;
        used += took;
    }
    (atten, used)
}

/// The release from `from` for up to `time` seconds, and the time it took.
/// A carrier that lands on a nonzero L4 carries on to silence at the same
/// rate, as the running envelope does; a modulator holds there.
fn released_atten(env: &DxEnvelope, from: f64, time: f64) -> (f64, f64) {
    let (atten, used) = segment(env.step_db[3], from, env.target_db[3], time);
    let landed = atten == env.target_db[3];
    if !env.terminating || !landed || atten >= SILENCE_DB {
        return (atten, used);
    }
    let (atten, more) = segment(env.step_db[3], atten, SILENCE_DB, time - used);
    (atten, used + more)
}

/// One segment from `from` toward `target` (attenuations in dB) at `slope`
/// dB a second, for up to `time` seconds: where it gets to and the time it
/// took. Which way it goes is decided by where the target sits, as the
/// running envelope decides it.
fn segment(slope: f64, from: f64, target: f64, time: f64) -> (f64, f64) {
    if target >= from {
        let needed = (target - from) / slope;
        return if time < needed { (from + slope * time, time) } else { (target, needed) };
    }
    // Climbing: the headroom multiplier is the number of whole seventeenths
    // of the range the level still sits below full scale, at least one, and
    // it steps down as each one is crossed. Counted down here rather than
    // recomputed from the level, so a level landing exactly on a boundary
    // cannot be counted twice.
    let mut band = ((HEADROOM_BANDS * from / SILENCE_DB).ceil() - 1.0).clamp(0.0, HEADROOM_BANDS);
    let (mut atten, mut used) = (from, 0.0);
    loop {
        let floor = if band >= 2.0 { band * SILENCE_DB / HEADROOM_BANDS } else { f64::NEG_INFINITY };
        let stop = floor.max(target);
        let speed = band.max(1.0) * slope;
        let needed = (atten - stop) / speed;
        if time - used < needed {
            return (atten - speed * (time - used), time);
        }
        used += needed;
        atten = stop;
        if stop == target {
            return (atten, used);
        }
        band -= 1.0;
    }
}

/// The pictures against the code they picture. The envelope and the LFO
/// are driven on their own rather than through a voice, and nothing in
/// either is random — the sample-and-hold shape, the one random thing, is
/// not compared.
#[cfg(test)]
mod tests {
    use super::*;

    /// The panel's defaults with the selectors on `voice`.
    fn panel(voice: usize) -> [f32; PARAM_COUNT] {
        let mut params = PARAM_DEFAULTS;
        (params[P_BANK], params[P_PATCH]) = voice_knobs(voice);
        params
    }

    #[test]
    fn every_algorithm_has_a_carrier_and_only_feedback_loops_back() {
        for index in 0..32 {
            let picture = algorithm_picture(index);
            assert!(picture.carriers.contains(&true), "algorithm {} has no carrier", index + 1);
            for op in 0..NUM_OPERATORS {
                if op != picture.feedback {
                    assert!(!picture.modulates[op][op], "algorithm {}: OP{} modulates itself", index + 1, op + 1);
                }
            }
            // The feedback is a link into the operator it bends.
            assert!(
                (0..NUM_OPERATORS).any(|from| picture.modulates[from][picture.feedback]),
                "algorithm {}: no feedback link",
                index + 1
            );
        }
        // Past the end reads as the last rather than panicking.
        assert_eq!(algorithm_picture(99), algorithm_picture(31));
    }

    /// Algorithms 1 and 32 as the DX7 manual draws them, and the two that
    /// loop through a stack rather than round one operator.
    #[test]
    fn the_algorithms_are_the_manuals() {
        let links = |picture: &AlgorithmPicture| {
            let mut all = Vec::new();
            for (from, row) in picture.modulates.iter().enumerate() {
                for (to, &on) in row.iter().enumerate() {
                    if on {
                        all.push((from + 1, to + 1));
                    }
                }
            }
            all
        };
        // 1: 6→5→4→3 and 2→1, carriers 1 and 3, feedback round 6.
        let one = algorithm_picture(0);
        assert_eq!(one.carriers, [true, false, true, false, false, false]);
        assert_eq!(links(&one), vec![(2, 1), (4, 3), (5, 4), (6, 5), (6, 6)]);
        assert_eq!(one.feedback, 5);
        // 32: six carriers, nothing between them, feedback round 6.
        let last = algorithm_picture(31);
        assert_eq!(last.carriers, [true; NUM_OPERATORS]);
        assert_eq!(links(&last), vec![(6, 6)]);
        assert_eq!(last.feedback, 5);
        // 4 and 6: the loop comes back up to OP6 from OP4 and from OP5.
        assert_eq!(links(&algorithm_picture(3)), vec![(2, 1), (3, 2), (4, 6), (5, 4), (6, 5)]);
        assert_eq!(links(&algorithm_picture(5)), vec![(2, 1), (4, 3), (5, 6), (6, 5)]);
        // And the selectors pick the voice's own: E.PIANO 1 is algorithm 5.
        assert_eq!(algorithm_of(&PARAM_DEFAULTS), 4);
    }

    /// How far in time the running envelope may sit from the drawn one, in
    /// samples. A climb steps by its headroom multiplier for a whole sample,
    /// the multiplier it started the sample with, so every seventeenth it
    /// crosses puts it a fraction of a sample ahead of the solved climb — the
    /// steepest climbs in the bank cross several seventeenths in one sample
    /// and finish in one where the solved climb takes three — and every
    /// segment that lands mid-sample gives a fraction back. Three samples at
    /// 48 kHz is the most the bank needs, and two is not enough: a sixteenth
    /// of a millisecond, far below anything a picture can show.
    const SHIFT_SAMPLES: f64 = 3.0;

    /// The drawn envelope against the running one for every operator of a
    /// spread of the factory voices, at the panel's default knobs and with
    /// the knobs at the patch's own times: a key held into the sustain and
    /// let go, and a key let go in the middle of the attack.
    ///
    /// Within 0.01 of the drawn envelope moved, key-down and key-up
    /// together, by no more than [`SHIFT_SAMPLES`]. Moved as a whole rather
    /// than read at a nearby instant, because a key let go during a segment
    /// releases from wherever the running envelope had got to, so its head
    /// start carries into the release.
    #[test]
    fn the_drawn_envelopes_are_the_running_envelopes() {
        let sr = 48_000.0;
        // A spread of the bank, and every voice with an operator that
        // releases to a level above silence: modulators hold there, carriers
        // carry on down.
        let voices = (0..FACTORY_VOICE_COUNT)
            .filter(|&v| v % 16 == 0 || presets()[v].ops.iter().any(|op| op.levels[3] > 0));
        for voice in voices {
            for knobs in [None, Some(1.0f32)] {
                let mut params = panel(voice);
                if let Some(k) = knobs {
                    for index in [P_ATTACK, P_DECAY, P_SUSTAIN, P_RELEASE] {
                        params[index] = k;
                    }
                }
                let preset = selected_voice(&params);
                let carriers = algorithm(preset.algorithm).carriers;
                for op in 0..NUM_OPERATORS {
                    let span = op_env_span(&params, op).min(2.0);
                    for gate in [0.6, 0.004] {
                        let mut env = DxEnvelope::new(sr);
                        env.configure(&preset.ops[op], preset.sounding(60), &EnvKnobs::read(&params), carriers.contains(&op));
                        env.trigger();
                        let gate_n = (gate * sr) as usize;
                        // The drawn level at sample `at` read `shift` samples
                        // away, with the key let go `moved` samples later.
                        let drawn = |at: f64, shift: f64, moved: f64| {
                            op_env_level(&params, op, (gate_n as f64 + moved) / sr, (at + shift) / sr)
                        };
                        // Whether `running` is within 0.01 of a level the drawn
                        // envelope passes through within the shift, read on a
                        // grid fine enough that a sharp corner is not missed.
                        let reaches = |running: f64, at: f64, moved: f64| {
                            let steps = (SHIFT_SAMPLES * 16.0) as i32;
                            let (low, high) = (-steps..=steps)
                                .map(|s| drawn(at, f64::from(s) / 16.0, moved))
                                .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
                            running > low - 0.01 && running < high + 0.01
                        };
                        for i in 0..gate_n + (span * sr) as usize {
                            if i == gate_n {
                                env.release();
                            }
                            let running = env.tick();
                            let at = (i + 1) as f64;
                            if (running - drawn(at, 0.0, 0.0)).abs() < 0.01 || reaches(running, at, 0.0) {
                                continue;
                            }
                            let steps = (SHIFT_SAMPLES * 2.0) as i32;
                            assert!(
                                i + 1 >= gate_n
                                    && (-steps..=steps).any(|m| reaches(running, at, f64::from(m) / 2.0)),
                                "voice {voice} OP{} knobs {knobs:?} gate {gate}, sample {i}: running {running}, drawn {}",
                                op + 1,
                                drawn(at, 0.0, 0.0)
                            );
                        }
                    }
                }
            }
        }
    }

    /// The drawn LFO against the running one for every shape a factory
    /// voice can be drawn exactly in, through its delay, passing over the
    /// samples at a jump. Key sync parks the running LFO half a cycle in,
    /// which the picture draws for a voice that syncs: the saws land where
    /// they always do, and the triangle, square and sine start half a cycle
    /// in. A voice that does not sync is drawn from the start of a cycle,
    /// and run synced here it is the picture upside down.
    #[test]
    fn the_drawn_lfo_is_the_running_lfo() {
        let sr = 48_000.0;
        for (waveform, upside_down) in [
            (LfoWave::Triangle, true),
            (LfoWave::SawDown, false),
            (LfoWave::SawUp, false),
            (LfoWave::Square, true),
            (LfoWave::Sine, true),
        ] {
            // A factory voice with this shape, one with a delay where the
            // bank has one, run with key sync on so its phase is known.
            let with = |delayed: bool| {
                presets().iter().position(|p| p.lfo.waveform == waveform && (p.lfo.delay > 0) == delayed)
            };
            let voice = with(true).or_else(|| with(false)).expect("a factory voice with this shape");
            let params = panel(voice);
            let picture = lfo_picture(&params);
            let mut lfo = Lfo::new(sr);
            lfo.configure(&LfoPreset { sync: true, ..selected_voice(&params).lfo });
            lfo.keydown();
            let dt = picture.hz / sr;
            for i in 0..(4.0 * sr) as usize {
                let frame = lfo.tick();
                let running = frame.delay * (frame.value * 2.0 - 1.0);
                let t = (i + 1) as f64 / sr;
                let phase = (t * picture.hz).fract();
                let near = |edge: f64| (phase - edge).abs() < 2.0 * dt;
                let jumps = !matches!(waveform, LfoWave::Triangle | LfoWave::Sine);
                if jumps && (near(0.0) || near(1.0) || (waveform == LfoWave::Square && near(0.5))) {
                    continue;
                }
                let turned = upside_down && !selected_voice(&params).lfo.sync;
                let drawn = picture.level(t) * if turned { -1.0 } else { 1.0 };
                assert!((running - drawn).abs() < 0.01, "voice {voice} {waveform:?} sample {i}: running {running}, drawn {drawn}");
            }
        }
    }
}
