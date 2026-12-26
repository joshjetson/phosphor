//! The panel's words: every copy of a block — the second oscillator, the
//! second filter, the second envelope — reads and names its controls as
//! the first does, and the warps that read the other oscillator name it.

use std::mem::discriminant;

use crate::wavetable::bank::patch;
use crate::wavetable::labels::{discrete_label, reading};
use crate::wavetable::panel::{
    env, env_param, filt, filter_param, osc, osc_param, steps, ENVS, FILTERS, OSCS, WARPS,
};
use crate::wavetable::warp::Warp;

/// A kind of block: how many copies, how many fields each, and where field
/// `f` of copy `c` is.
type Block = (usize, usize, fn(usize, usize) -> usize);

/// Each field of each copy of a block reads in the first copy's units —
/// the same kind of reading, or none where the first has none — and every
/// position of its switches has a word.
#[test]
fn every_copy_of_a_block_reads_as_the_first() {
    let panel = patch(0);
    let blocks: [Block; 3] = [(OSCS, osc::COUNT, osc_param), (FILTERS, filt::COUNT, filter_param), (ENVS, env::COUNT, env_param)];
    for (copies, fields, param) in blocks {
        for field in 0..fields {
            let kind = |index: usize| reading(&panel, index).as_ref().map(discriminant);
            let first = kind(param(0, field));
            for copy in 1..copies {
                let index = param(copy, field);
                assert_eq!(kind(index), first, "copy {copy}, field {field}");
                if let Some(count) = steps(index) {
                    for at in 0..count {
                        let knob = crate::switch::knob_for(at, count);
                        assert!(discrete_label(index, knob).is_some(), "copy {copy}, field {field}, position {at}");
                    }
                }
            }
        }
    }
}

/// The second envelope's sustain is a level and its curves are bends, as
/// the first's are — not times.
#[test]
fn the_second_envelope_reads_its_sustain_and_curves_as_the_first() {
    let panel = patch(0);
    assert_eq!(reading(&panel, env_param(1, env::SUSTAIN)), None);
    assert!(matches!(reading(&panel, env_param(1, env::FALL_CURVE)), Some(crate::reading::Reading::Signed(_))));
}

/// The warps that read the other oscillator name it: A's read B, B's read A.
#[test]
fn the_cross_warps_name_the_other_oscillator() {
    let fm = crate::switch::knob_for(Warp::ALL.iter().position(|&w| w == Warp::Fm).unwrap(), WARPS);
    assert_eq!(discrete_label(osc_param(0, osc::WARP), fm), Some("fm from b"));
    assert_eq!(discrete_label(osc_param(1, osc::WARP), fm), Some("fm from a"));
}
