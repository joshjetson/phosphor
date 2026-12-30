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
    let numbered: [(InstrumentType, &[&str], usize); 4] = [
        (InstrumentType::Jupiter8, &phosphor_dsp::jupiter::PATCH_NUMBERS, 1),
        (InstrumentType::Juno60, &phosphor_dsp::juno::PATCH_NUMBERS, 1),
        (InstrumentType::Juno106, &phosphor_dsp::juno::j106::PATCH_NUMBERS, 2),
        (InstrumentType::Synth, &phosphor_dsp::synth::PATCH_SLOTS, 1),
    ];
    // The Juno-106's library labels lead with their place in their bank.
    let j106_sizes = banks(InstrumentType::Juno106).unwrap();
    for (at, label) in phosphor_dsp::juno::j106::PATCH_LABELS.iter().enumerate().skip(phosphor_dsp::juno::j106::FACTORY_COUNT) {
        let (_, slot) = locate(j106_sizes, at);
        assert!(label.starts_with(&format!("{:02} ", slot + 1)), "{label} is not in its bank");
    }
    // The CS-80's labels lead with their place in their bank: after the
    // bank's letter in A (the chart) and B, alone in the library banks,
    // whose names the bank row says.
    let sizes = banks(InstrumentType::Cs80).unwrap();
    for (at, label) in phosphor_dsp::cs80::PATCH_LABELS.iter().enumerate() {
        let (bank, slot) = locate(sizes, at);
        let letter = if bank < 2 { bank_name(InstrumentType::Cs80, bank) } else { String::new() };
        assert!(label.starts_with(&format!("{letter}{:02} ", slot + 1)), "{label} is not in its bank");
    }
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
            // The sixth program of the first bank, or its last where it is
            // shorter: the wavetable synth's first bank is its Init alone.
            let slot = 5.min(sizes[0] - 1);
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
/// at most — the TEO-5's with the program's category, and on a one-knob
/// instrument against the bank's size, so stepping round a bank is seen
/// to come round. (Before, the Jupiter, the Junos and the phosphor synth
/// said nothing of the place, and a Juno-106 stepped round its bank of
/// eight looked like a bank of eight.)
#[test]
fn the_program_control_is_named_by_its_place_in_the_bank() {
    use phosphor_dsp::{cs80, dx7, juno::j106, jupiter, organ, prophet6, teo5};
    let teo = panel_on(InstrumentType::Teo5, 2 * 16 + 6);
    let want = format!("07 {}", teo5::program_tag(2 * 16 + 6));
    assert_eq!(name(InstrumentType::Teo5, &teo, teo5::P_PROGRAM), Some(want));
    assert_eq!(name(InstrumentType::Teo5, &teo, teo5::P_BANK), None);
    let p6 = panel_on(InstrumentType::Prophet6, 247);
    assert_eq!(name(InstrumentType::Prophet6, &p6, prophet6::P_PROGRAM).as_deref(), Some("prog 47"));
    let dx7 = panel_on(InstrumentType::DX7, 32 + 31);
    assert_eq!(name(InstrumentType::DX7, &dx7, dx7::P_PATCH).as_deref(), Some("prog 32"));
    let jupiter = panel_on(InstrumentType::Jupiter8, 9);
    assert_eq!(name(InstrumentType::Jupiter8, &jupiter, jupiter::P_PATCH).as_deref(), Some("2/8"));
    let juno106 = panel_on(InstrumentType::Juno106, 8 * 15 + 7);
    assert_eq!(name(InstrumentType::Juno106, &juno106, j106::P_PATCH).as_deref(), Some("8/8"), "B88");
    let cs80 = panel_on(InstrumentType::Cs80, 12);
    assert_eq!(name(InstrumentType::Cs80, &cs80, cs80::P_PATCH).as_deref(), Some("2/16"), "B02");
    let b3 = panel_on(InstrumentType::B3, 11);
    assert_eq!(name(InstrumentType::B3, &b3, organ::P_PATCH).as_deref(), Some("12/28"));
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

/// A bank row is drawn over exactly the one-knob controls numbered in more
/// than one bank, and every bank of every banked instrument has a name the
/// instrument's own numbers give it.
#[test]
fn the_one_knob_banks_get_a_named_row() {
    use InstrumentType as I;
    let rows: Vec<I> = BANKED.into_iter().filter(|&i| bank_row(i).is_some()).collect();
    assert_eq!(rows, [I::Jupiter8, I::Juno60, I::Juno106, I::Synth, I::Cs80, I::Wavetable]);
    for instrument in rows {
        assert_eq!(bank_row(instrument), Some(program_control(instrument)));
    }
    let names = |i: I| (0..banks(i).unwrap().len()).map(|b| bank_name(i, b)).collect::<Vec<_>>();
    assert_eq!(
        names(I::Juno106),
        [
            "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8",
            "bass", "lead", "pad", "strings", "brass", "keys", "organ", "pluck", "bells", "synth", "arp/seq", "perc/fx",
        ]
    );
    assert_eq!(names(I::Juno60), ["1", "2", "3", "4", "5", "6", "7"]);
    assert_eq!(names(I::Synth), ["P", "A", "B", "M", "W"]);
    assert_eq!(
        names(I::Cs80),
        [
            "A", "B", "charts", "brass", "strings", "pad 1", "pad 2", "pad 3", "lead 1", "lead 2", "lead 3", "bass 1",
            "bass 2", "keys 1", "keys 2", "pluck", "perc", "seq", "fx 1", "fx 2",
        ]
    );
    assert_eq!(names(I::Wavetable), ["init", "bass", "lead", "pad", "pluck", "keys", "chord", "seq", "fx", "texture"]);
    assert_eq!(
        names(I::Prophet6),
        [
            "1",
            "2",
            "3",
            "4",
            "5",
            "leads & bass",
            "motion pads",
            "bass & pluck",
            "brass & pads",
            "motion & fx"
        ]
    );
    assert_eq!(bank_label(I::Juno106, &panel_on(I::Juno106, 8 * 9 + 3)).as_deref(), Some("B2"));
}

#[test]
fn prophet6_steps_across_factory_and_expansion_banks() {
    let mut panel = panel_on(InstrumentType::Prophet6, 42);
    let bank_ctl = bank_control(InstrumentType::Prophet6).unwrap();
    let expected = [
        "1",
        "2",
        "3",
        "4",
        "5",
        "leads & bass",
        "motion pads",
        "bass & pluck",
        "brass & pads",
        "motion & fx",
    ];
    for (bank, &label) in expected.iter().enumerate() {
        assert_eq!(
            selected(InstrumentType::Prophet6, &panel),
            Some(bank * 100 + 42)
        );
        assert_eq!(
            bank_label(InstrumentType::Prophet6, &panel).as_deref(),
            Some(label)
        );
        assert!(step(
            InstrumentType::Prophet6,
            &mut panel,
            bank_ctl,
            true,
            false
        ));
    }
    assert_eq!(
        selected(InstrumentType::Prophet6, &panel),
        Some(42),
        "wrapped back to bank 1"
    );
}

/// Every program of every bank is its own sound: no two factory panels of
/// an instrument are the same once the selectors are set aside — the
/// proof that the 128 the add browser counts on the Juno-106 are 128, not
/// a few decoded over and over. (The DX7 keeps its voices inside the
/// plugin, so its panels are alike by design.)
#[test]
fn every_program_is_its_own_sound() {
    for instrument in BANKED.into_iter().filter(|&i| i != InstrumentType::DX7) {
        let selectors = crate::factory::selectors(instrument);
        let panels: Vec<Vec<f32>> = factory::sounds(instrument)
            .into_iter()
            .map(|sound| sound.params.iter().enumerate().filter(|(i, _)| !selectors.contains(i)).map(|(_, v)| *v).collect())
            .collect();
        for (a, first) in panels.iter().enumerate() {
            for (b, second) in panels.iter().enumerate().skip(a + 1) {
                assert_ne!(first, second, "{instrument:?}: programs {a} and {b} are the same panel");
            }
        }
    }
}

/// What a turn says: nothing inside a bank, the bank's start come round
/// to with the bank H/L reaches next, and every bank landed in — the first
/// again, or a shorter bank's last.
#[test]
fn a_turn_says_where_it_came_round_or_landed() {
    use InstrumentType as I;
    assert_eq!(turn_message(I::Juno106, 0, 1, Turn::Program(1)), None);
    assert_eq!(
        turn_message(I::Juno106, 7, 0, Turn::Program(1)).as_deref(),
        Some("bank A1 starts over \u{00b7} 1/8 Brass \u{00b7} H/L for bank A2")
    );
    assert_eq!(
        turn_message(I::Juno106, 0, 7, Turn::Program(-1)).as_deref(),
        Some("bank A1 comes round \u{00b7} 8/8 Piano I \u{00b7} H/L for bank perc/fx")
    );
    assert_eq!(turn_message(I::Juno106, 120, 0, Turn::Bank(true)).as_deref(), Some("bank A1, the first again \u{00b7} 1/8 Brass"));
    let clamped = turn_message(I::Cs80, 11 + 15, 10, Turn::Bank(true)).unwrap();
    assert!(clamped.starts_with("bank A has 11, so on its last \u{00b7} 11/11 "), "{clamped}");
    let organ = turn_message(I::B3, 27, 0, Turn::Program(1)).unwrap();
    assert!(organ.starts_with("round again \u{00b7} 1/28 Jazz Trio"), "{organ}");
    assert_eq!(turn_message(I::DX7, 31, 0, Turn::Program(1)).map(|m| m.starts_with("cartridge ROM1A starts over")), Some(true));
}

#[test]
fn dx7_bank_stepping_walks_factory_and_expansion_banks() {
    use InstrumentType as I;
    let list = banks(I::DX7).unwrap();
    assert_eq!(list.len(), 32);
    assert_eq!(list.iter().sum::<usize>(), 1024);

    let bank_ctrl = bank_control(I::DX7).unwrap();

    // Stepping forward from ROM4B (bank 7, patch 5 -> 229) lands in EPIANO 1 (bank 8, patch 5 -> 261).
    let mut params = panel_on(I::DX7, 7 * 32 + 5);
    assert!(step(I::DX7, &mut params, bank_ctrl, true, false));
    assert_eq!(selected(I::DX7, &params), Some(8 * 32 + 5));
    let msg_exp = turn_message(I::DX7, 7 * 32 + 5, 8 * 32 + 5, Turn::Bank(true)).unwrap();
    assert!(msg_exp.contains("EPIANO 1"), "{msg_exp}");

    // Stepping forward from the last bank (ELECTRO, bank 31, patch 5) wraps back to ROM1A (bank 0, patch 5).
    let mut params = panel_on(I::DX7, 31 * 32 + 5);
    assert!(step(I::DX7, &mut params, bank_ctrl, true, false));
    assert_eq!(selected(I::DX7, &params), Some(5));
    let msg = turn_message(I::DX7, 31 * 32 + 5, 5, Turn::Bank(true)).unwrap();
    assert!(msg.contains("ROM1A"), "{msg}");

    // Stepping backward from ROM1A wraps to the last bank (ELECTRO).
    let mut params = panel_on(I::DX7, 5);
    assert!(step(I::DX7, &mut params, bank_ctrl, false, false));
    assert_eq!(selected(I::DX7, &params), Some(31 * 32 + 5));
    let msg_back = turn_message(I::DX7, 5, 31 * 32 + 5, Turn::Bank(false)).unwrap();
    assert!(msg_back.contains("ELECTRO"), "{msg_back}");
}
