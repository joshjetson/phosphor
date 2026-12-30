//! The factory bank: the bytes, the decoder, the names.

use crate::switch::selector;

use super::super::patch::*;
use super::super::*;

/// A panel back into the eighteen bytes of a patch dump: the inverse of the
/// decoder, for proving it loses nothing.
fn encode(panel: &[f32; PARAM_COUNT]) -> [u8; PATCH_BYTES] {
    let mut bytes = [0u8; PATCH_BYTES];
    for (slider, &param) in SLIDERS.iter().enumerate() {
        bytes[slider] = (panel[param] * 127.0).round() as u8;
    }
    let switch = |param: usize, count: usize| selector(panel[param], count);
    let on = |param: usize, mask: u8| if switch(param, 2) == 1 { mask } else { 0 };
    let chorus = match switch(P_CHORUS, 4) {
        0 => SW1_CHORUS_OFF,
        // I+II cannot be stored; I is the nearest the instrument can keep.
        1 | 3 => SW1_CHORUS_I,
        _ => 0,
    };
    bytes[16] = SW1_RANGE[switch(P_RANGE, 3)] | on(P_PULSE, SW1_PULSE) | on(P_SAW, SW1_SAW) | chorus;
    bytes[17] = on(P_PWM_MODE, SW2_PWM_MANUAL)
        | on(P_ENV_POLARITY, SW2_ENV_INVERT)
        | on(P_VCA_MODE, SW2_VCA_GATE)
        | ((3 - switch(P_HPF, 4) as u8) << SW2_HPF_SHIFT);
    bytes
}

fn panel(patch: usize) -> [f32; PARAM_COUNT] {
    params_for_patch_keeping(patch_knob(patch), &PARAM_DEFAULTS)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[test]
fn the_rom_is_the_shape_the_decoder_expects() {
    assert_eq!(rom().len(), 2304);
    for (patch, number) in PATCH_NUMBERS.iter().enumerate() {
        let bytes = rom_bytes(patch);
        assert!(bytes[..16].iter().all(|&b| b <= 127), "{number} has a slider past 127");
        let (sw1, sw2) = (bytes[16], bytes[17]);
        assert_eq!((sw1 & 0b111).count_ones(), 1, "{number} range bits {sw1:#04x}");
        assert_eq!(sw1 & 0x80, 0, "{number} switch byte 1 bit 7");
        assert_eq!(sw2 & 0xE0, 0, "{number} switch byte 2 bits 5-7");
        // The PWM slider's converter tops out at 105 on the instrument.
        assert!(bytes[3] <= 105, "{number} PWM {}", bytes[3]);
    }
}

#[test]
fn the_rom_is_the_factory_bank() {
    assert_eq!(fnv1a(rom()), 0xa78d_ab9d_5baf_b386);
    assert_eq!(
        rom_bytes(0),
        [0x14, 0x31, 0x00, 0x66, 0x00, 0x23, 0x0D, 0x3A, 0x00, 0x56, 0x6C, 0x03, 0x31, 0x2D, 0x20, 0x00, 0x51, 0x11]
    );
    assert_eq!(
        rom_bytes(127),
        [0x32, 0x00, 0x00, 0x2D, 0x00, 0x26, 0x54, 0x20, 0x00, 0x7F, 0x65, 0x00, 0x31, 0x37, 0x00, 0x38, 0x39, 0x19]
    );
}

#[test]
fn every_patch_round_trips() {
    for (patch, number) in PATCH_NUMBERS.iter().enumerate() {
        assert_eq!(encode(&panel(patch)), rom_bytes(patch), "{number}");
    }
}

#[test]
fn a11_decodes_as_the_brass_it_is() {
    // 16' saw, chorus I, PWM manual at 102, HPF 1, the envelope 3/49/45/32.
    let p = panel(0);
    let label = |index| discrete_label(index, p[index]).unwrap();
    assert_eq!(label(P_RANGE), "16'");
    assert_eq!((label(P_SAW), label(P_PULSE)), ("on", "off"));
    assert_eq!(label(P_CHORUS), "I");
    assert_eq!(label(P_PWM_MODE), "MAN");
    assert_eq!(label(P_HPF), "1");
    assert_eq!(label(P_VCA_MODE), "ENV");
    assert_eq!(label(P_ENV_POLARITY), "norm");
    let byte = |index: usize| (p[index] * 127.0).round() as u8;
    assert_eq!([byte(P_PWM), byte(P_CUTOFF), byte(P_RESO), byte(P_ENV_MOD)], [102, 35, 13, 58]);
    assert_eq!([byte(P_ATTACK), byte(P_DECAY), byte(P_SUSTAIN), byte(P_RELEASE)], [3, 49, 45, 32]);
    assert_eq!(byte(P_SUB), 0);
}

#[test]
fn bank_statistics_match_the_research() {
    let count = |param: usize, steps: usize, position: usize| {
        (0..FACTORY_COUNT).filter(|&p| selector(panel(p)[param], steps) == position).count()
    };
    assert_eq!([count(P_HPF, 4, 0), count(P_HPF, 4, 1), count(P_HPF, 4, 2), count(P_HPF, 4, 3)], [70, 29, 10, 19]);
    assert_eq!([count(P_CHORUS, 4, 0), count(P_CHORUS, 4, 1), count(P_CHORUS, 4, 2)], [65, 40, 23]);
    assert_eq!(count(P_CHORUS, 4, 3), 0, "no patch can store I+II");
    assert_eq!([count(P_RANGE, 3, 0), count(P_RANGE, 3, 1), count(P_RANGE, 3, 2)], [38, 61, 29]);
    assert_eq!(count(P_VCA_MODE, 2, 1), 28);
    assert_eq!(count(P_ENV_POLARITY, 2, 1), 26);
    assert_eq!(count(P_PWM_MODE, 2, 1), 68);
}

#[test]
fn names_and_labels() {
    assert_eq!((PATCH_NAMES[0], PATCH_NAMES[127]), ("Brass", "Owgan"));
    for (i, number) in PATCH_NUMBERS.iter().enumerate() {
        let want = format!("{}{}{}", ["A", "B"][i / 64], i % 64 / 8 + 1, i % 8 + 1);
        assert_eq!(*number, want, "patch {i}");
        let label = PATCH_LABELS[i];
        assert!(label.starts_with(&format!("{number} ")), "{label:?} does not lead with its number");
        assert!(label.chars().count() <= 12, "{label:?} is too wide for the panel");
        assert!(!PATCH_NAMES[i].is_empty());
        assert_eq!(patch_index(patch_knob(i)), i, "patch {i}'s knob");
        assert_eq!(discrete_label(P_PATCH, patch_knob(i)), Some(label));
    }
    assert_eq!(FACTORY_BANKS * PATCHES_PER_BANK, FACTORY_COUNT);
    assert_eq!(BANK_SIZES.iter().sum::<usize>(), PATCH_COUNT);
    // The factory list's playing notes are hints, not part of the names.
    assert_eq!(patch_hint(31), Some(Hint::Unison), "A48 is voiced for unison");
    assert_eq!(patch_hint(13), Some(Hint::OctaveUp), "A26 is played an octave up");
    assert_eq!(patch_hint(58), Some(Hint::OctaveDown), "A83 is played an octave down");
    assert_eq!(patch_hint(0), None);
    assert_eq!((0..PATCH_COUNT).filter(|&p| patch_hint(p).is_some()).count(), 8);
}

#[test]
fn a_patch_load_keeps_the_performance_controls() {
    let mut current = PARAM_DEFAULTS;
    for index in PERFORM {
        current[index] = 0.9;
    }
    let loaded = params_for_patch_keeping(patch_knob(40), &current);
    for index in PERFORM {
        assert_eq!(loaded[index], 0.9, "{} was not kept", PARAM_NAMES[index]);
    }
    assert_eq!(patch_index(loaded[P_PATCH]), 40);
    // A panel saved before the performance controls existed gets defaults.
    let short = params_for_patch_keeping(patch_knob(3), &current[..P_ASSIGN]);
    for index in PERFORM {
        assert_eq!(short[index], PARAM_DEFAULTS[index]);
    }
}

#[test]
fn the_defaults_are_a11_with_the_bender_a_whole_tone() {
    assert_eq!(patch_index(PARAM_DEFAULTS[P_PATCH]), 0);
    assert_eq!(discrete_label(P_ASSIGN, PARAM_DEFAULTS[P_ASSIGN]), Some("POLY 1"));
    assert_eq!(discrete_label(P_PORTA, PARAM_DEFAULTS[P_PORTA]), Some("off"));
    assert_eq!(discrete_label(P_BEND_DCO, PARAM_DEFAULTS[P_BEND_DCO]), Some("2 st"));
    assert_eq!(PARAM_DEFAULTS[P_BEND_VCF], 0.0);
    assert_eq!(Assign::from_knob(PARAM_DEFAULTS[P_ASSIGN]), Assign::Poly1);
}

#[test]
fn switches_step_one_position_per_press() {
    for (index, name) in PARAM_NAMES.iter().enumerate() {
        let Some(count) = discrete_steps(index) else {
            assert_eq!(step_discrete(index, 0.42, true), 0.42, "slider {name} moved");
            continue;
        };
        let mut knob = 0.0;
        for step in 1..count {
            knob = step_discrete(index, knob, true);
            assert_eq!(selector(knob, count), step, "{name} up to {step}");
        }
        assert_eq!(selector(step_discrete(index, knob, true), count), count - 1, "{name} ran off the top");
        assert!(discrete_label(index, knob).is_some());
    }
}
