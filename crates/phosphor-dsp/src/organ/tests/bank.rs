//! The programs and how a registration is written.

use crate::organ::registration::{self, RegistrationError};
use crate::organ::*;

/// A new organ opens on the first program, and a program change keeps the
/// performance controls where the player put them.
#[test]
fn the_first_program_is_the_default_and_a_change_keeps_the_performance() {
    assert_eq!(PARAM_DEFAULTS[P_PATCH], patch_knob(0));
    assert_eq!(PATCH_NAMES[0], "Jazz Trio");
    let mut playing = PARAM_DEFAULTS;
    for index in PERFORM {
        playing[index] = 0.123;
    }
    let loaded = params_for_patch_keeping(patch_knob(6), &playing);
    assert_eq!(patch_index(loaded[P_PATCH]), 6);
    assert!(PERFORM.iter().all(|&i| loaded[i] == 0.123));
    assert_eq!(Set::UpperB.registration(&loaded), "80 0808 000");
}

/// Every program has a name of its own.
#[test]
fn every_program_has_its_own_name() {
    let mut names = PATCH_NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), PATCH_COUNT);
}

/// A registration reads with or without spaces, writes grouped 2-4-3,
/// and a 9 or a wrong count says why.
#[test]
fn a_registration_reads_and_writes_as_organists_do() {
    assert_eq!(registration::parse::<9>("888000000"), Ok([8, 8, 8, 0, 0, 0, 0, 0, 0]));
    assert_eq!(registration::parse::<9>("88 8000 000"), registration::parse::<9>("888000000"));
    assert_eq!(registration::parse::<2>("5 0"), Ok([5, 0]));
    assert_eq!(registration::parse::<9>("889"), Err(RegistrationError::NotADrawbar));
    assert_eq!(registration::parse::<9>("88"), Err(RegistrationError::Count { wanted: 9, got: 2 }));
    assert_eq!(registration::text(&[8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.4]), "88 8000 000");
    assert_eq!(registration::text(&[5.0, 0.0]), "5 0");
    assert_eq!(RegistrationError::NotADrawbar.message(), "drawbars go 0 to 8");
}
