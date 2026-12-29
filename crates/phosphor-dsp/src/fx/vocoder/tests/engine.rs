//! The engine against the plan's measured targets.

use super::*;
use crate::testkit::tone_amplitude;

/// **No buzz.** A 100 Hz voice on a 100 Hz carrier at the fastest default
/// times: the third harmonic the followers put on it is 65 dB or more
/// down (the prototype measured −71.6; a rectifier at the same times,
/// −22.7). The bands alone, nothing added.
#[test]
fn the_followers_do_not_buzz() {
    let frames = 96_000;
    let voice = sine(100.0, 0.5, frames);
    let carrier = sine(100.0, 0.5, frames);
    for (attack, release) in [(0.5f32, 5.0f32), (1.0, 15.0)] {
        let mut v = vocoder(&[
            (PARAM_ATTACK_MS, attack),
            (PARAM_RELEASE_MS, release),
            (PARAM_EVEN, 0.0),
            (PARAM_SIBILANCE, 0.0),
            (PARAM_HISS, 0.0),
            (PARAM_SPREAD, 0.0),
        ]);
        let out = mono(run(&mut v, &voice, &carrier, 512));
        let tail = &out[frames / 2..];
        let (first, third) = (tone_amplitude(tail, 100.0, FS), tone_amplitude(tail, 300.0, FS));
        let db = 20.0 * (third / first).log10();
        eprintln!("{attack}/{release} ms: third harmonic {db:.1} dB");
        assert!(db < -65.0, "{attack}/{release} ms: third harmonic {db:.1} dB");
    }
}

/// With `even` at its default the carrier's own level is followed as a
/// quadrature pair too, so it adds no buzz of its own.
#[test]
fn even_does_not_buzz() {
    let frames = 96_000;
    let voice = sine(100.0, 0.5, frames);
    let carrier = sine(100.0, 0.5, frames);
    let mut v = vocoder(&[(PARAM_SIBILANCE, 0.0), (PARAM_HISS, 0.0), (PARAM_SPREAD, 0.0)]);
    let out = mono(run(&mut v, &voice, &carrier, 512));
    let tail = &out[frames / 2..];
    let db = 20.0 * (tone_amplitude(tail, 300.0, FS) / tone_amplitude(tail, 100.0, FS)).log10();
    eprintln!("even 60%: third harmonic {db:.1} dB");
    assert!(db < -60.0, "even 60%: third harmonic {db:.1} dB");
}

/// **No voice, the synth plays dry**: with no key the slot hands its input
/// on untouched, sample for sample. With one it vocodes.
#[test]
fn with_no_voice_the_carrier_passes() {
    let carrier = saw_chord(&[48.0], 0.2, 4_800);
    let mut v = vocoder(&[]);
    let (mut l, mut r) = (carrier.clone(), carrier.clone());
    v.process(&mut l, &mut r, None);
    assert!(l.iter().zip(&carrier).all(|(a, b)| a.to_bits() == b.to_bits()), "a voiceless vocoder changed the synth");
    assert!(!v.take_readings().engaged);
    // A voice arrives: the output is the vocoder now, not the synth.
    let voice = sine(220.0, 0.3, 9_600);
    let carrier = saw_chord(&[48.0], 0.2, 9_600);
    let out = mono(run(&mut v, &voice, &carrier, 256));
    let differs = out[4_800..].iter().zip(&carrier[4_800..]).any(|(a, b)| (a - b).abs() > 1e-3);
    assert!(differs, "a voice made no difference");
    assert!(v.take_readings().engaged);
}

/// On the mic's own track with the robot, no key is needed: the voice is
/// the track, the robot the carrier, and the output sings on the robot's
/// note.
#[test]
fn on_the_mic_s_track_the_robot_talks() {
    let mut v = vocoder(&[(PARAM_VOICE, 1.0), (PARAM_CARRIER, 2.0), (PARAM_NOTE, 57.0), (PARAM_SIBILANCE, 0.0), (PARAM_HISS, 0.0)]);
    let voice = super::speech::sentence();
    let (mut l, mut r) = (voice.clone(), voice.clone());
    v.process(&mut l, &mut r, None);
    assert!(rms_db(&l) > -40.0, "the robot said nothing: {:.1} dB", rms_db(&l));
    // Its energy is on A3's harmonics.
    let a3 = carrier::note_hz(57.0);
    let on = tone_amplitude(&l, 2.0 * a3, FS);
    let off = tone_amplitude(&l, 2.5 * a3, FS);
    assert!(on > 4.0 * off, "the robot is not on its note: {on} against {off}");
}

/// **The voice gate**: under the threshold the bands close and the output
/// is silent; over it the voice speaks.
#[test]
fn the_gate_keeps_the_room_out() {
    let carrier = saw_chord(&[48.0, 52.0, 55.0], 0.1, 48_000);
    let room = sine(1_000.0, 0.001, 48_000); // −63 dBFS
    let mut v = vocoder(&[(PARAM_GATE_DB, -55.0), (PARAM_SIBILANCE, 0.0)]);
    let out = mono(run(&mut v, &room, &carrier, 256));
    assert!(rms_db(&out[24_000..]) < -100.0, "the room came through the gate: {:.1} dB", rms_db(&out[24_000..]));
    let voice = sine(1_000.0, 0.05, 48_000); // −29 dBFS
    let out = mono(run(&mut v, &voice, &carrier, 256));
    assert!(rms_db(&out[24_000..]) > -60.0, "the voice did not open the gate: {:.1} dB", rms_db(&out[24_000..]));
}

/// **Hold** keeps the vowel when the voice stops; let go, the bands fall.
/// Held with nothing to hold, it says so.
#[test]
fn hold_keeps_the_vowel() {
    let carrier = saw_chord(&[48.0, 52.0, 55.0], 0.1, 96_000);
    let mut voice = sine(700.0, 0.2, 48_000);
    voice.extend(std::iter::repeat_n(0.0, 48_000));
    let mut v = vocoder(&[(PARAM_SIBILANCE, 0.0), (PARAM_HISS, 0.0)]);
    let (l, r) = run(&mut v, &voice[..24_000], &carrier[..24_000], 256);
    let speaking = rms_db(&mono((l, r))[12_000..]);
    v.set_param_natural(PARAM_HOLD, 1.0);
    let held = mono(run(&mut v, &voice[24_000..], &carrier[24_000..], 256));
    let after = rms_db(&held[48_000..]);
    assert!((after - speaking).abs() < 3.0, "the hold let the vowel go: {after:.1} against {speaking:.1} dB");
    assert!(v.take_readings().holding);
    v.set_param_natural(PARAM_HOLD, 0.0);
    let released = mono(run(&mut v, &vec![0.0; 24_000], &carrier[..24_000], 256));
    assert!(rms_db(&released[12_000..]) < -100.0, "let go, the bands stayed open");
    // Held from silence: nothing.
    let mut v = vocoder(&[(PARAM_HOLD, 1.0)]);
    let _ = run(&mut v, &vec![0.0; 4_800], &carrier[..4_800], 256);
    let readings = v.take_readings();
    assert!(readings.holding && readings.held_nothing, "an empty hold did not say so");
    // ...until a sound comes, which it catches and keeps after the voice
    // stops — and the same after a reset (a stop, a reload) with the hold
    // left on.
    for reset in [false, true] {
        if reset {
            v.reset();
        }
        let caught = mono(run(&mut v, &voice, &carrier, 256));
        let after = rms_db(&caught[72_000..]);
        assert!(after > speaking - 6.0, "reset {reset}: the hold caught nothing: {after:.1} against {speaking:.1} dB");
        assert!(!v.take_readings().held_nothing);
    }
}

/// **Formant shift moves the formant**: a voice band's peak, an octave up,
/// lands an octave's worth of bands higher.
#[test]
fn formant_shift_moves_the_formant() {
    let carrier = saw_chord(&[36.0], 0.3, 48_000);
    let voice = sine(600.0, 0.2, 48_000);
    let loudest = |shift: f32| {
        let mut v = vocoder(&[(PARAM_FORMANT, shift), (PARAM_SIBILANCE, 0.0), (PARAM_HISS, 0.0)]);
        let _ = run(&mut v, &voice, &carrier, 256);
        let readings = v.take_readings();
        (0..readings.bands).max_by(|&a, &b| readings.level[a].total_cmp(&readings.level[b])).unwrap()
    };
    let (plain, up) = (loudest(0.0), loudest(12.0));
    assert!(up >= plain + 2, "an octave up moved the formant from band {plain} to {up}");
}
