//! The bender: a keyboard's pitch wheel and mod wheel.

use super::*;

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

#[test]
fn the_lever_is_not_held_back_by_the_lfo_delay() {
    // The delay holds the panel's vibrato off for its first stretch; a push
    // on the lever is heard at once.
    // The first second of the note, inside the slider's 2.8 s hold.
    let swing = |dco_lfo: f32, wheels: &[MidiEvent]| {
        let mut s = Juno60Synth::new();
        s.init(44100.0, 64);
        s.set_parameter(P_CHORUS, knob_for(0, 4));
        s.set_parameter(P_VCF_LFO, 0.0);
        s.set_parameter(P_DCO_LFO, dco_lfo);
        s.set_parameter(P_LFO_DELAY, 1.0);
        let out = process_buffers(&mut s, &[&[note_on(69, 100, 0)], wheels].concat(), 690);
        let tail = &out[out.len() / 4..];
        let ups: Vec<f64> = (1..tail.len())
            .filter(|&i| tail[i - 1] <= 0.0 && tail[i] > 0.0)
            .map(|i| (i - 1) as f64 + f64::from(tail[i - 1] / (tail[i - 1] - tail[i])))
            .collect();
        let periods: Vec<f64> = ups.windows(2).map(|w| w[1] - w[0]).collect();
        let (short, long) = periods.iter().fold((f64::MAX, 0.0f64), |(s, l), &p| (s.min(p), l.max(p)));
        1200.0 * (long / short).log2()
    };
    assert!(swing(1.0, &[]) < 10.0, "the panel's vibrato came through during the hold");
    assert!(swing(0.0, &[cc(1, 127, 0)]) > 60.0, "the lever's vibrato waited for the delay");
}
