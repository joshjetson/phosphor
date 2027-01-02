//! Every instrument's patch names and switch words fit the side column's
//! label room, and every control's name its eight: the checks that keep
//! the column from running off its edge as banks grow.

use super::*;

/// The DX7's voice names come from the ROM and run to ten characters —
/// longer than any other instrument's patch names, and long enough to fall
/// off the end of the panel if the layout is ever tightened.
#[test]
fn every_dx7_voice_name_fits_the_fx_panel() {
    // A selector row is " \u{25B6} " plus the parameter name padded to 8,
    // plus a space; whatever is left is the label's.
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for voice in 0..phosphor_dsp::dx7::VOICE_COUNT {
        let name = phosphor_dsp::dx7::voice_name(voice);
        assert!(name.chars().count() <= room,
            "voice {voice} {name:?} needs {} of the {room} columns the panel leaves",
            name.chars().count());
    }
    for bank in phosphor_dsp::dx7::BANK_NAMES {
        assert!(bank.chars().count() <= room, "bank {bank:?} does not fit");
    }
    // The parameter names have to fit their own column too, or the label
    // is pushed right and the assertion above stops meaning anything.
    for name in phosphor_dsp::dx7::PARAM_NAMES {
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The Juno's factory names run to twenty characters — MYSTERIOUS
/// INVENTION — and a player refers to a patch by its number, so the panel
/// label is the number and as much of the name as fits. This is the test
/// that keeps the abbreviating honest: every label carries its number and
/// none of them runs off the end.
#[test]
fn every_juno_patch_label_fits_the_fx_panel() {
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..phosphor_dsp::juno::PATCH_COUNT {
        let label = phosphor_dsp::juno::PATCH_LABELS[index];
        assert!(label.chars().count() <= room,
            "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
            label.chars().count());
        let number = phosphor_dsp::juno::PATCH_NUMBERS[index];
        assert!(label.starts_with(number),
            "patch {index} {label:?} does not lead with its number {number:?}");
    }
    // Every other switch on the panel shares that column.
    for index in 0..phosphor_dsp::juno::PARAM_COUNT {
        if let Some(label) = phosphor_dsp::juno::discrete_label(index, 0.5) {
            assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
        }
        let name = phosphor_dsp::juno::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The Juno-106's labels lead with their group, bank and patch, `A11`,
/// and every switch position on its panel shares the same column.
#[test]
fn every_juno106_label_fits_the_fx_panel() {
    use phosphor_dsp::juno::j106;
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;
    for (label, number) in j106::PATCH_LABELS.iter().zip(j106::PATCH_NUMBERS) {
        assert!(label.chars().count() <= room, "{label:?} needs more than the {room} columns the panel leaves");
        assert!(label.starts_with(number), "{label:?} does not lead with its number {number:?}");
    }
    for (index, name) in j106::PARAM_NAMES.iter().enumerate() {
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        let mut knob = 0.0;
        while let Some(label) = j106::discrete_label(index, knob) {
            assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
            let next = j106::step_discrete(index, knob, true);
            if next == knob {
                break;
            }
            knob = next;
        }
    }
}

/// The CS-80's patch labels and every switch word on both channels fit
/// the column, and every name its eight.
#[test]
fn every_cs80_label_fits_the_fx_panel() {
    use phosphor_dsp::cs80;
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;
    for label in cs80::PATCH_LABELS {
        assert!(label.chars().count() <= room, "{label:?} needs more than the {room} columns the panel leaves");
    }
    for (index, name) in cs80::PARAM_NAMES.iter().enumerate() {
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        let mut knob = 0.0;
        while let Some(label) = cs80::discrete_label(index, knob) {
            assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
            let next = cs80::step_discrete(index, knob, true);
            if next == knob {
                break;
            }
            knob = next;
        }
    }
}

/// The wavetable synth's patch names, its tables' names and every
/// switch word — a matrix slot's every source and destination included
/// — fit the column, and every control's name its eight.
#[test]
fn every_wavetable_label_fits_the_fx_panel() {
    use phosphor_dsp::wavetable::{self, panel};
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;
    for name in wavetable::bank::PATCH_NAMES {
        assert!(name.chars().count() <= room, "{name:?} needs more than the {room} columns the panel leaves");
    }
    for (index, name) in wavetable::PARAM_NAMES.iter().enumerate() {
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
        let mut knob = 0.0;
        while let Some(label) = wavetable::discrete_label(index, knob) {
            assert!(label.chars().count() <= room, "switch label {label:?} does not fit");
            let next = panel::step_discrete(index, knob, true);
            if next == knob {
                break;
            }
            knob = next;
        }
    }
}

/// The Rhodes has no factory patch numbers to lead with — the instrument
/// has no patch memory at all — so its bank is named after the pianos it
/// is, and every one of those names has to fit the column on its own.
#[test]
fn every_rhodes_patch_name_fits_the_fx_panel() {
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..phosphor_dsp::rhodes::PATCH_COUNT {
        let name = phosphor_dsp::rhodes::PATCH_NAMES[index];
        assert!(name.chars().count() <= room,
            "patch {index} {name:?} needs {} of the {room} columns the panel leaves",
            name.chars().count());
    }
    for index in 0..phosphor_dsp::rhodes::PARAM_COUNT {
        for position in [0.0, 0.3, 0.6, 1.0] {
            if let Some(label) = phosphor_dsp::rhodes::discrete_label(index, position) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        let name = phosphor_dsp::rhodes::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The Little Phatty's bank is a hundred patches of our own, named rather
/// than numbered for the same reason the Rhodes' is: the numbers on the
/// hardware belong to Moog's factory set, which is not what this is.
#[test]
fn every_little_phatty_patch_name_fits_the_fx_panel() {
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..phosphor_dsp::phatty::PATCH_COUNT {
        let name = phosphor_dsp::phatty::PATCH_NAMES[index];
        assert!(name.chars().count() <= room,
            "patch {index} {name:?} needs {} of the {room} columns the panel leaves",
            name.chars().count());
    }
    // Forty-one controls, eighteen of them selectors, and every one of
    // those prints a word in the same column.
    for index in 0..phosphor_dsp::phatty::PARAM_COUNT {
        for position in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0] {
            if let Some(label) = phosphor_dsp::phatty::discrete_label(index, position) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        let name = phosphor_dsp::phatty::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The phosphor synth carries 229 patches across four sets, which is more
/// than any other instrument here and the reason its labels lead with a
/// slot code: at that size a name on its own does not tell a player where
/// in the bank they are standing. The microKORG set's names are Korg's
/// own and run to eighteen characters — Techstep Ring Bass — so the label
/// is `A42 TechRing` and the full name survives in `PATCH_NAMES`.
///
/// Its panel is also the widest in the project: 67 controls, 25 of them
/// selectors, and every one of those prints a word in the same column.
#[test]
fn every_phosphor_panel_label_fits_the_fx_panel() {
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..phosphor_dsp::synth::PATCH_COUNT {
        let label = phosphor_dsp::synth::PATCH_LABELS[index];
        assert!(label.chars().count() <= room,
            "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
            label.chars().count());
        let slot = phosphor_dsp::synth::PATCH_SLOTS[index];
        let short: String = slot.chars().filter(|c| *c != '.').collect();
        assert!(label.starts_with(&short),
            "patch {index} {label:?} does not lead with its slot {slot:?}");
        assert!(label.chars().count() > short.chars().count() + 1,
            "patch {index} {label:?} is a slot with no name after it");
        assert!(!phosphor_dsp::synth::PATCH_NAMES[index].is_empty(),
            "patch {index} has no full name");
    }
    for name in phosphor_dsp::synth::BANK_NAMES {
        assert!(name.chars().count() <= room, "set name {name:?} does not fit");
    }
    for index in 0..phosphor_dsp::synth::PARAM_COUNT {
        for position in [0.0, 0.3, 0.6, 1.0] {
            if let Some(label) = phosphor_dsp::synth::discrete_label(index, position) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        let name = phosphor_dsp::synth::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The Jupiter's panel grew from sixteen controls to thirty-two, seven of
/// them switches that print a word rather than a bar. Every one of those
/// words, and every parameter name, has to fit the column it is given.
///
/// Its factory names run to twenty characters — MUSIC OF THE SPHERES —
/// and a player refers to a patch by its number, so the panel label is the
/// number and as much of the name as fits, exactly as on the Juno. This is
/// what keeps the abbreviating honest: every label carries its number,
/// none of them runs off the end, and the full name survives in
/// `PATCH_NAMES` for anything with room to print it.
#[test]
fn every_jupiter_panel_label_fits_the_fx_panel() {
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..phosphor_dsp::jupiter::PATCH_COUNT {
        let label = phosphor_dsp::jupiter::PATCH_LABELS[index];
        assert!(label.chars().count() <= room,
            "patch {index} {label:?} needs {} of the {room} columns the panel leaves",
            label.chars().count());
        let number = phosphor_dsp::jupiter::PATCH_NUMBERS[index];
        assert!(label.starts_with(number),
            "patch {index} {label:?} does not lead with its number {number:?}");
        // A label that is only its number would fit and say nothing, and
        // the full name has to survive somewhere for a caller with room
        // to print it. Twenty characters is the longest Roland gave any
        // of them: MUSIC OF THE SPHERES, which the label shortens to
        // SPHERES rather than to a run of initials.
        assert!(label.len() > number.len() + 1,
            "patch {index} {label:?} is a number with no name after it");
        let name = phosphor_dsp::jupiter::PATCH_NAMES[index];
        assert!(!name.is_empty() && name.chars().count() <= 20,
            "patch {index} name {name:?} is not a factory name");
    }
    for index in 0..phosphor_dsp::jupiter::PARAM_COUNT {
        for position in [0.0, 0.3, 0.6, 1.0] {
            if let Some(label) = phosphor_dsp::jupiter::discrete_label(index, position) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        let name = phosphor_dsp::jupiter::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The TEO-5 is the widest panel in the rack — 147 controls, 88 of them
/// selectors, 48 of which are the modulation matrix — and its sixty-five
/// destination names and 256 program names all have to fit the same
/// twelve columns.
#[test]
fn every_teo_five_panel_label_fits_the_fx_panel() {
    use phosphor_dsp::teo5;
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..teo5::PROGRAM_COUNT {
        let label = teo5::program_label(index);
        assert!(
            label.chars().count() <= room,
            "program {index} {label:?} needs {} of the {room} columns the panel leaves",
            label.chars().count()
        );
        let name = teo5::program_name(index);
        assert!(!name.is_empty() && name.chars().count() <= 20,
            "program {index} name {name:?} is not a factory name");
        assert!(name.starts_with(label),
            "program {index} label {label:?} is not the front of its name {name:?}");
    }

    let mut params = vec![0.0f32; teo5::PARAM_COUNT];
    for index in 0..teo5::PARAM_COUNT {
        for position in [0.0f32, 0.3, 0.6, 1.0] {
            params[index] = position;
            if let Some(label) = teo5::discrete_label(&params, index) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        params[index] = 0.0;
        let name = teo5::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}

/// The Prophet-6 is the widest panel in the rack — 84 controls, 44 of
/// them selectors — and the only one whose preset names come out of a ROM
/// rather than being written by hand, so nothing stops one of Sequential's
/// twenty-character names from running off the end except this.
#[test]
fn every_prophet_six_panel_label_fits_the_fx_panel() {
    use phosphor_dsp::prophet6;
    const LABEL_COLUMN: usize = 12;
    let room = FX_PANEL_W as usize - LABEL_COLUMN;

    for index in 0..prophet6::PROGRAM_COUNT {
        let label = prophet6::program_label(index);
        assert!(
            label.chars().count() <= room,
            "program {index} {label:?} needs {} of the {room} columns the panel leaves",
            label.chars().count()
        );
        let name = prophet6::program_name(index);
        assert!(!name.is_empty() && name.chars().count() <= 20,
            "program {index} name {name:?} is not a factory name");
        assert!(name.starts_with(label),
            "program {index} label {label:?} is not the front of its name {name:?}");
    }

    let mut params = vec![0.0f32; prophet6::PARAM_COUNT];
    for index in 0..prophet6::PARAM_COUNT {
        for position in [0.0f32, 0.3, 0.6, 1.0] {
            params[index] = position;
            if let Some(label) = prophet6::discrete_label(&params, index) {
                assert!(label.chars().count() <= room,
                    "switch label {label:?} does not fit");
            }
        }
        params[index] = 0.0;
        let name = prophet6::PARAM_NAMES[index];
        assert!(name.chars().count() <= 8, "parameter name {name:?} overflows its column");
    }
}
