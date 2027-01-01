//! Resting: with every key up the CS-80 is not run, and sounds the same to
//! the bit for it — with the ring modulator, the noise, the sub
//! oscillator's noise and each chorus position all turning in the silence.

use crate::rest_check::{frames, note, rests_alike, Step, MAX_BLOCK};

use super::*;

fn started(params: [f32; PARAM_COUNT]) -> Cs80 {
    let mut synth = Cs80::new();
    synth.init(RATE, MAX_BLOCK);
    synth.params = params;
    synth
}

#[test]
fn every_key_up_rests_and_sounds_the_same() {
    for chorus in [0.0, 0.5, 1.0] {
        let mut params = PARAM_DEFAULTS;
        params[P_CHORUS] = chorus;
        params[P_RING_MOD] = 0.6;
        params[P_RING_DEPTH] = 0.8;
        params[P_SUB_FUNCTION] = 1.0;
        params[P_SUB_VCO] = 0.4;
        for c in 0..CHANNELS {
            params[ch(c, C_NOISE)] = 0.5;
            params[ch(c, C_RELEASE)] = 0.1;
        }
        let chord: Vec<_> = [48, 55, 64].iter().map(|&n| note(true, n, 7)).collect();
        let release: Vec<_> = [48, 55, 64].iter().map(|&n| note(false, n, 0)).collect();
        let turn = |p: &mut dyn Plugin| {
            p.set_parameter(P_RING_SPEED, 0.9);
            p.set_parameter(P_CHORUS_SPEED, 0.2);
        };
        let rested = rests_alike(
            &mut started(params),
            &mut started(params),
            &[
                Step::Play(frames(0.3, RATE), chord.clone()),
                Step::Play(frames(1.5, RATE), release.clone()),
                Step::Touch(&turn),
                Step::Play(frames(0.3, RATE), vec![]),
                Step::Play(frames(0.3, RATE), [48, 55, 64].iter().map(|&n| note(true, n, 91)).collect()),
                Step::Play(frames(1.5, RATE), release),
            ],
        );
        assert!(rested > frames(1.0, RATE), "chorus {chorus}: rested only {rested} frames");
    }
}
