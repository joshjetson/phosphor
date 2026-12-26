//! Every patch's level on the test chord, printed (ignored: a measurement).

use super::*;
use crate::testkit::rms;

#[test]
#[ignore]
fn print_every_patch_level() {
    for (patch, name) in PATCH_NAMES.iter().enumerate() {
        let mut synth = cs80(params_for_patch_keeping(patch_knob(patch), &PARAM_DEFAULTS));
        let mut events = Vec::new();
        for key in [60, 64, 67, 71] {
            events.push(at(0.0, 0x90, key, 100));
            events.push(at(1.0, 0x80, key, 0));
        }
        let (left, _) = render(&mut synth, &events, 1.0);
        println!("{patch:2} {name:32} {:.4} ({:.1} dB)", rms(&left), 20.0 * rms(&left).log10());
    }
}
