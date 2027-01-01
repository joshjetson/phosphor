//! Resting: with every voice free the Prophet-6 is not run, and sounds the
//! same to the bit for it — its LFO, the effect slots' sweeps and the
//! bucket brigade's wandering clock turning on in the silence.

use phosphor_plugin::Plugin;

use crate::rest_check::{frames, note, rests_alike, Step, MAX_BLOCK};
use crate::switch::knob_for;

use super::*;

const SR: f64 = 48_000.0;

/// The default panel with a quick release, the distortion up, and the two
/// slots at `a` and `b`, their feedback down so a delay's tail is short.
fn started(a: usize, b: usize) -> Prophet6 {
    let mut synth = Prophet6::new();
    synth.init(SR, MAX_BLOCK);
    for (index, value) in [
        (P_A_RELEASE, 0.0),
        (P_DISTORTION, 0.5),
        (P_FX_ON, knob_for(1, 2)),
        (P_FXA_TYPE, knob_for(a, FX_A_TYPES.len())),
        (P_FXA_P1, 0.1),
        (P_FXA_P2, 0.0),
        (P_FXB_TYPE, knob_for(b, FX_B_TYPES.len())),
        (P_FXB_P1, 0.1),
        (P_FXB_P2, 0.0),
    ] {
        synth.set_parameter(index, value);
    }
    synth
}

#[test]
fn every_effect_rests_and_sounds_the_same() {
    let chord = |on: bool, at: u32| [48u8, 55, 64].iter().map(|&n| note(on, n, at)).collect::<Vec<_>>();
    let faster = |p: &mut dyn Plugin| p.set_parameter(P_FXA_P1, 0.7);
    let slots = (0..FX_A_TYPES.len()).map(|a| (a, fx::OFF)).chain([(fx::BBD, fx::CHORUS), (fx::OFF, fx::DDL)]);
    for (a, b) in slots {
        let rested = rests_alike(
            &mut started(a, b),
            &mut started(a, b),
            &[
                Step::Play(frames(0.2, SR), chord(true, 7)),
                // A line counts as empty once a whole line's length of
                // silence has gone in, a second and a little for the delays.
                Step::Play(frames(3.0, SR), chord(false, 0)),
                Step::Touch(&faster),
                Step::Play(frames(0.3, SR), vec![]),
                Step::Play(frames(0.2, SR), chord(true, 33)),
            ],
        );
        assert!(rested > 0, "{} into {} never rested", FX_A_TYPES[a], FX_B_TYPES[b]);
    }
}
