use super::*;
use crate::factory;

/// Every instrument with banks, and its program and bank controls.
const BANKED: [InstrumentType; 13] = [
    InstrumentType::Prophet6,
    InstrumentType::Teo5,
    InstrumentType::DX7,
    InstrumentType::Jupiter8,
    InstrumentType::Juno60,
    InstrumentType::Juno106,
    InstrumentType::Synth,
    InstrumentType::Odyssey,
    InstrumentType::LittlePhatty,
    InstrumentType::Rhodes,
    InstrumentType::B3,
    InstrumentType::Cs80,
    InstrumentType::Wavetable,
];

fn program_control(instrument: InstrumentType) -> usize {
    controls(instrument).unwrap().0
}

fn bank_control(instrument: InstrumentType) -> Option<usize> {
    controls(instrument).unwrap().1
}

/// A panel on program `at`, as a song saved on it holds it.
fn panel_on(instrument: InstrumentType, at: usize) -> Vec<f32> {
    let mut params = crate::preset::defaults(instrument);
    select(instrument, &mut params, at);
    crate::discrete::reload_panel_for_selector(instrument, &mut params, program_control(instrument));
    params
}

fn start_of(sizes: &[usize], bank: usize) -> usize {
    sizes[..bank].iter().sum()
}

/// The banks add up to the whole factory set, and on the one-knob
/// instruments they fall where the instrument's own numbering says a bank
/// starts — the first character of `11`, `A.11`, `M.01`, and the first two
/// of the Juno-106's `A11`, whose banks run A1 to A8 and B1 to B8.
#[test]
fn the_banks_are_the_instruments_own() {
    for instrument in BANKED {
        let total: usize = banks(instrument).unwrap().iter().sum();
        assert_eq!(total, factory::sounds(instrument).len(), "{instrument:?}");
    }
    let numbered: [(InstrumentType, &[&str], usize); 5] = [
        (InstrumentType::Jupiter8, &phosphor_dsp::jupiter::PATCH_NUMBERS, 1),
        (InstrumentType::Juno60, &phosphor_dsp::juno::PATCH_NUMBERS, 1),
        (InstrumentType::Juno106, &phosphor_dsp::juno::j106::PATCH_NUMBERS, 2),
        (InstrumentType::Synth, &phosphor_dsp::synth::PATCH_SLOTS, 1),
        // The CS-80's labels lead with their bank, A (the chart) or B.
        (InstrumentType::Cs80, &phosphor_dsp::cs80::PATCH_LABELS, 1),
    ];
    for (instrument, numbers, bank_chars) in numbered {
        let bank_of = |number: &str| number.chars().take(bank_chars).collect::<String>();
        let sizes = banks(instrument).unwrap();
        for (at, number) in numbers.iter().enumerate() {
            let (bank, _) = locate(sizes, at);
            let first = bank_of(numbers[start_of(sizes, bank)]);
            assert_eq!(bank_of(number), first, "{instrument:?} {number} is not in its bank");
            if at > 0 && locate(sizes, at - 1).0 != bank {
                assert_ne!(bank_of(numbers[at - 1]), first, "{instrument:?} bank starts early at {number}");
            }
        }
    }
    // The drum rack's kits and the sampler have no programs to step.
    assert!(banks(InstrumentType::DrumRack).is_none());
    assert!(banks(InstrumentType::Sampler).is_none());
}

/// What a saved song points at is read here exactly as the session's own
/// numbering reads it, so every old song opens on the program it was saved
/// on and steps from there.
#[test]
fn the_program_is_read_as_the_session_numbers_it() {
    for instrument in BANKED {
        for sound in factory::sounds(instrument) {
            let saved = factory::index_of(instrument, &sound.params);
            assert_eq!(selected(instrument, &sound.params), saved, "{instrument:?} {:?}", sound.position);
            let at = saved.unwrap();
            assert_eq!(factory::index_of(instrument, &panel_on(instrument, at)), Some(at), "{instrument:?} {at}");
        }
    }
}

/// The owner's rule: stepping the program never leaves its bank. Up past the
/// last comes round to the first of the same bank, down past the first to
/// the last, and the program it lands on is loaded whole.
#[test]
fn a_program_step_stays_in_its_bank_and_comes_round() {
    for instrument in BANKED {
        let sizes = banks(instrument).unwrap();
        let control = program_control(instrument);
        for bank in [0, sizes.len() / 2, sizes.len() - 1] {
            let first = start_of(sizes, bank);
            let mut params = panel_on(instrument, first);
            for slot in 1..sizes[bank] {
                assert!(step(instrument, &mut params, control, true, false));
                assert_eq!(selected(instrument, &params), Some(first + slot), "{instrument:?} bank {bank}");
            }
            assert!(step(instrument, &mut params, control, true, false));
            assert_eq!(selected(instrument, &params), Some(first), "{instrument:?} bank {bank} did not come round");
            assert_eq!(params, panel_on(instrument, first), "{instrument:?}: the program was not loaded whole");
            assert!(step(instrument, &mut params, control, false, false));
            let last = first + sizes[bank] - 1;
            assert_eq!(selected(instrument, &params), Some(last), "{instrument:?} bank {bank} down from the first");
            assert_eq!(params, panel_on(instrument, last));
        }
    }
}

/// The bank control, and the stride on the program control where there is
/// no bank control of its own: the next bank on the same program number,
/// clamped into a shorter bank, round from the last bank to the first.
#[test]
fn a_bank_step_keeps_the_program_number() {
    for instrument in BANKED {
        let sizes = banks(instrument).unwrap();
        if sizes.len() == 1 {
            continue;
        }
        let program = program_control(instrument);
        let roads: Vec<(usize, bool)> =
            bank_control(instrument).map(|bank| (bank, false)).into_iter().chain([(program, true)]).collect();
        for (control, coarse) in roads {
            let slot = 5;
            let mut params = panel_on(instrument, slot);
            for bank in 1..sizes.len() {
                assert!(step(instrument, &mut params, control, true, coarse));
                let want = start_of(sizes, bank) + slot.min(sizes[bank] - 1);
                assert_eq!(selected(instrument, &params), Some(want), "{instrument:?} to bank {bank}");
                assert_eq!(params, panel_on(instrument, want), "{instrument:?}: the program was not loaded whole");
            }
            assert!(step(instrument, &mut params, control, true, coarse));
            assert_eq!(selected(instrument, &params), Some(slot), "{instrument:?} did not come round to bank 1");
            assert!(step(instrument, &mut params, control, false, coarse));
            let last = sizes.len() - 1;
            assert_eq!(selected(instrument, &params), Some(start_of(sizes, last) + slot.min(sizes[last] - 1)));
        }
    }
}

/// A program number past the end of a shorter bank lands on its last, and
/// coming back does not invent the number it lost.
#[test]
fn a_shorter_bank_clamps_the_program_number() {
    // The phosphor synth's P bank holds eleven, its A bank sixty-four.
    let sizes = banks(InstrumentType::Synth).unwrap();
    let a_50 = start_of(sizes, 1) + 49;
    assert_eq!(turned(sizes, a_50, Turn::Bank(false)), 10, "A.72 down a bank is P.11");
    assert_eq!(turned(sizes, a_50, Turn::Bank(true)), start_of(sizes, 2) + 49);
    assert_eq!(turned(sizes, start_of(sizes, 2) + 49, Turn::Bank(true)), start_of(sizes, 3) + 39, "M has forty");
}

/// The stride where there is only one bank: ten programs, round inside it.
#[test]
fn one_bank_strides_ten_and_comes_round() {
    for instrument in [InstrumentType::Odyssey, InstrumentType::LittlePhatty, InstrumentType::Rhodes] {
        let size = banks(instrument).unwrap()[0];
        let control = program_control(instrument);
        let mut params = panel_on(instrument, 0);
        assert!(step(instrument, &mut params, control, true, true));
        assert_eq!(selected(instrument, &params), Some(10));
        let mut params = panel_on(instrument, 3);
        assert!(step(instrument, &mut params, control, false, true));
        assert_eq!(selected(instrument, &params), Some(size - 7), "{instrument:?}");
    }
}

/// Any other control is not this module's, and is left alone.
#[test]
fn other_controls_are_left_alone() {
    let mut params = crate::preset::defaults(InstrumentType::Teo5);
    let before = params.clone();
    assert!(!step(InstrumentType::Teo5, &mut params, phosphor_dsp::teo5::P_CUTOFF, true, false));
    assert_eq!(params, before);
    let mut kit = crate::preset::defaults(InstrumentType::DrumRack);
    assert!(!step(InstrumentType::DrumRack, &mut kit, phosphor_dsp::drum_rack::P_KIT, true, false));
}

/// The program control's name says its place in its bank, in eight columns
/// at most — the TEO-5's with the program's category.
#[test]
fn the_program_control_is_named_by_its_place_in_the_bank() {
    use phosphor_dsp::{dx7, jupiter, prophet6, teo5};
    let teo = panel_on(InstrumentType::Teo5, 2 * 16 + 6);
    let want = format!("07 {}", teo5::program_tag(2 * 16 + 6));
    assert_eq!(name(InstrumentType::Teo5, &teo, teo5::P_PROGRAM), Some(want));
    assert_eq!(name(InstrumentType::Teo5, &teo, teo5::P_BANK), None);
    let p6 = panel_on(InstrumentType::Prophet6, 247);
    assert_eq!(name(InstrumentType::Prophet6, &p6, prophet6::P_PROGRAM).as_deref(), Some("prog 47"));
    let dx7 = panel_on(InstrumentType::DX7, 32 + 31);
    assert_eq!(name(InstrumentType::DX7, &dx7, dx7::P_PATCH).as_deref(), Some("prog 32"));
    // The Jupiter's labels carry their own number.
    let jupiter = panel_on(InstrumentType::Jupiter8, 9);
    assert_eq!(name(InstrumentType::Jupiter8, &jupiter, jupiter::P_PATCH), None);
    for instrument in BANKED {
        for sound in factory::sounds(instrument) {
            if let Some(name) = name(instrument, &sound.params, program_control(instrument)) {
                assert!(name.chars().count() <= 8, "{instrument:?}: {name:?} is wider than a name");
            }
        }
    }
}

/// A number typed into a program control is its place in the bank the
/// panel is on, as the instrument counts — never an amount.
#[test]
fn a_typed_number_is_a_place_in_the_bank() {
    use phosphor_dsp::{jupiter, prophet6, teo5};
    let p6 = panel_on(InstrumentType::Prophet6, 247);
    let knob = knob_for_number(InstrumentType::Prophet6, &p6, prophet6::P_PROGRAM, 57).unwrap();
    let mut moved = p6.clone();
    moved[prophet6::P_PROGRAM] = knob;
    assert_eq!(selected(InstrumentType::Prophet6, &moved), Some(257), "bank 3, program 57");
    assert!(knob_for_number(InstrumentType::Prophet6, &p6, prophet6::P_PROGRAM, 100).is_none());
    let teo = panel_on(InstrumentType::Teo5, 16);
    let knob = knob_for_number(InstrumentType::Teo5, &teo, teo5::P_PROGRAM, 16).unwrap();
    let mut moved = teo.clone();
    moved[teo5::P_PROGRAM] = knob;
    assert_eq!(selected(InstrumentType::Teo5, &moved), Some(31));
    assert!(knob_for_number(InstrumentType::Teo5, &teo, teo5::P_PROGRAM, 0).is_none(), "the TEO counts from 1");
    let jupiter = panel_on(InstrumentType::Jupiter8, 0);
    assert!(knob_for_number(InstrumentType::Jupiter8, &jupiter, jupiter::P_PATCH, 3).is_none(), "its own numbers");
}
