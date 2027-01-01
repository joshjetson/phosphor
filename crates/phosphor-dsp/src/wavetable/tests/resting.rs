//! Resting: with every note over the synth is not run, and sounds the same
//! to the bit for it — its control ticks, its clock and a table's fade all
//! moving on in the silence.

use phosphor_plugin::{Plugin, TransportInfo};

use crate::rest_check::{frames, note, rests_alike, Step, MAX_BLOCK};
use crate::wavetable::bank::{patch_knob, PATCH_COUNT};
use crate::wavetable::panel::P_PATCH;
use crate::wavetable::table::factory;

use super::{WavetableSynth, SR};

fn started(patch: usize) -> WavetableSynth {
    let mut synth = WavetableSynth::new();
    synth.init(SR, MAX_BLOCK);
    synth.set_parameter(P_PATCH, patch_knob(patch));
    synth.deliver_factory_tables();
    synth
}

#[test]
fn every_note_over_rests_and_sounds_the_same() {
    for patch in [0, PATCH_COUNT / 3, 2 * PATCH_COUNT / 3, PATCH_COUNT - 1] {
        let chord = |on: bool, at: u32| [50u8, 57, 62].iter().map(|&n| note(on, n, at)).collect::<Vec<_>>();
        // A table swapped and the song started while it rests: the fade
        // steps on, and a free LFO's clock with it.
        let table = factory::table(3);
        let swap = |p: &mut dyn Plugin| {
            let _ = p.set_wavetable(0, table.clone());
            p.transport(&TransportInfo { tempo_bpm: 97.0, playing: true, beats: 8.0, seconds: 4.9, ..TransportInfo::default() });
        };
        let rested = rests_alike(
            &mut started(patch),
            &mut started(patch),
            &[
                Step::Play(frames(0.3, SR), chord(true, 11)),
                Step::Play(frames(4.0, SR), chord(false, 0)),
                Step::Touch(&swap),
                Step::Play(frames(0.2, SR), vec![]),
                Step::Play(frames(0.4, SR), chord(true, 45)),
            ],
        );
        assert!(rested > 0, "patch {patch} never rested");
    }
}
