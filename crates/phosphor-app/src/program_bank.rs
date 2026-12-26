//! Factory programs in banks: how the program and bank controls step.
//!
//! On a Prophet, a TEO or a DX7 the program buttons step inside the bank
//! that is selected and a separate bank control moves between banks, so a
//! player can hear everything in one bank by stepping through it. That is
//! the rule here, for every instrument with a factory set:
//!
//! - a program step stays in its bank and comes round inside it, the last
//!   program on to the first and the first back to the last;
//! - a bank step keeps the program number, clamped where the bank it lands
//!   in is shorter, and comes round from the last bank to the first;
//! - the stride key (`H`/`L`) on a program control is the bank step, which
//!   gives the instruments with one patch knob numbered in banks — the
//!   Jupiter's 11 to 88, the phosphor synth's P, A, B, M and W — a bank
//!   control without a new control on the panel. Where there is only one
//!   bank it strides ten programs instead.
//!
//! Nothing new is saved: the bank is read off the same selector positions a
//! session already stores, so every song opens on the program it was saved
//! on. Stepping is the panel's business only — the walk that numbers those
//! positions for the session format is `crate::discrete`'s, and stops at
//! the ends as it always has.

use crate::state::InstrumentType;
use phosphor_dsp::juno::j106;
use phosphor_dsp::{cs80, dx7, juno, jupiter, odyssey, organ, phatty, prophet6, rhodes, synth, teo5, wavetable};

/// How many programs the stride key moves on an instrument with one bank.
const STRIDE: i32 = 10;

// The banks each factory set comes in, in order. Where the instrument has
// two knobs they are its own counts; where it has one they are its own
// numbering — the tests check both against the instruments.
const PROPHET6: [usize; prophet6::BANK_COUNT] = [prophet6::PROGRAMS_PER_BANK; prophet6::BANK_COUNT];
const TEO5: [usize; teo5::BANK_COUNT] = [teo5::PROGRAMS_PER_BANK; teo5::BANK_COUNT];
const DX7: [usize; dx7::BANK_COUNT] = [dx7::PATCH_COUNT; dx7::BANK_COUNT];
/// 11 to 88: eight banks of eight.
const JUPITER: [usize; 8] = [8; 8];
/// 11 to 78: seven banks of eight.
const JUNO: [usize; 7] = [8; 7];
/// A11 to A88, then B11 to B88: sixteen banks of eight.
const JUNO106: [usize; j106::BANK_COUNT] = [j106::PATCHES_PER_BANK; j106::BANK_COUNT];
/// P.01–P.11, A.11–A.88, B.11–B.88, M.01–M.40, W.01–W.50.
const SYNTH: [usize; 5] = [11, 64, 64, 40, 50];
const ODYSSEY: [usize; 1] = [odyssey::PATCH_COUNT];
const PHATTY: [usize; 1] = [phatty::PATCH_COUNT];
const RHODES: [usize; 1] = [rhodes::PATCH_COUNT];
const B3: [usize; 1] = [organ::PATCH_COUNT];
/// A01 to A11, the factory chart's rows; B01 to B16, the house voicings.
const CS80: [usize; 2] = cs80::BANK_SIZES;
/// One list, stepped straight through: its categories are labels, not banks.
const WAVETABLE: [usize; 1] = [wavetable::bank::PATCH_COUNT];

/// One turn of a program or bank control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// This many programs along the bank, coming round inside it.
    Program(i32),
    /// The bank after (`true`) or before, on the same program number.
    Bank(bool),
}

/// The sizes of `instrument`'s banks, in order, or `None` where it has no
/// factory programs to step: the drum rack's kit knob runs on into the
/// player's own kits, and the sampler, the sequencer and a plugin have no
/// factory set of ours.
#[must_use]
pub fn banks(instrument: InstrumentType) -> Option<&'static [usize]> {
    Some(match instrument {
        InstrumentType::Prophet6 => &PROPHET6,
        InstrumentType::Teo5 => &TEO5,
        InstrumentType::DX7 => &DX7,
        InstrumentType::Jupiter8 => &JUPITER,
        InstrumentType::Juno60 => &JUNO,
        InstrumentType::Juno106 => &JUNO106,
        InstrumentType::Synth => &SYNTH,
        InstrumentType::Odyssey => &ODYSSEY,
        InstrumentType::LittlePhatty => &PHATTY,
        InstrumentType::Rhodes => &RHODES,
        InstrumentType::B3 => &B3,
        InstrumentType::Cs80 => &CS80,
        InstrumentType::Wavetable => &WAVETABLE,
        InstrumentType::DrumRack
        | InstrumentType::Sampler
        | InstrumentType::Sequencer
        | InstrumentType::Plugin(_) => return None,
    })
}

/// The program control, and the bank control where the instrument has one:
/// the factory set's own selectors, outermost first.
fn controls(instrument: InstrumentType) -> Option<(usize, Option<usize>)> {
    banks(instrument)?;
    match crate::factory::selectors(instrument) {
        [program] => Some((*program, None)),
        [bank, program] => Some((*program, Some(*bank))),
        _ => None,
    }
}

/// Whether `param` is `instrument`'s program control.
#[must_use]
pub fn is_program(instrument: InstrumentType, param: usize) -> bool {
    controls(instrument).is_some_and(|(program, _)| program == param)
}

/// What a press on control `param` does — `coarse` for the stride key — or
/// `None` when it is not a program or bank control.
#[must_use]
pub fn turn(instrument: InstrumentType, param: usize, up: bool, coarse: bool) -> Option<Turn> {
    let (program, bank) = controls(instrument)?;
    let one_bank = banks(instrument)?.len() == 1;
    let sign = if up { 1 } else { -1 };
    if param == program {
        Some(match (coarse, one_bank) {
            (false, _) => Turn::Program(sign),
            (true, false) => Turn::Bank(up),
            (true, true) => Turn::Program(sign * STRIDE),
        })
    } else if Some(param) == bank {
        Some(Turn::Bank(up))
    } else {
        None
    }
}

/// Where program `at`, counted through every bank, sits: its bank and its
/// place in it. Past the end it is the last program.
#[must_use]
pub fn locate(sizes: &[usize], at: usize) -> (usize, usize) {
    let mut start = 0;
    for (bank, &size) in sizes.iter().enumerate() {
        if at < start + size {
            return (bank, at - start);
        }
        start += size;
    }
    let last = sizes.len().saturating_sub(1);
    (last, sizes.get(last).map_or(0, |size| size.saturating_sub(1)))
}

/// The program `turn` lands on from program `at`.
///
/// The sums over the banks here and in [`locate`] are bounded: sixteen
/// banks at most (the TEO-5's), once a press.
#[must_use]
pub fn turned(sizes: &[usize], at: usize, turn: Turn) -> usize {
    let (bank, slot) = locate(sizes, at);
    let start = |bank: usize| sizes[..bank].iter().sum::<usize>();
    match turn {
        Turn::Program(steps) => {
            let size = sizes[bank] as i64;
            start(bank) + (slot as i64 + i64::from(steps)).rem_euclid(size) as usize
        }
        Turn::Bank(up) => {
            let count = sizes.len();
            let to = if up { (bank + 1) % count } else { (bank + count - 1) % count };
            start(to) + slot.min(sizes[to] - 1)
        }
    }
}

/// The program the panel is on, counted through every bank — the factory
/// set's own numbering, as `crate::factory::index_of` reads it, read here
/// in constant time off the instrument's own selector arithmetic.
#[must_use]
pub fn selected(instrument: InstrumentType, params: &[f32]) -> Option<usize> {
    let knob = |index: usize| params.get(index).copied().unwrap_or(0.0);
    Some(match instrument {
        InstrumentType::Prophet6 => prophet6::program_index(knob(prophet6::P_BANK), knob(prophet6::P_PROGRAM)),
        InstrumentType::Teo5 => teo5::program_index(knob(teo5::P_BANK), knob(teo5::P_PROGRAM)),
        InstrumentType::DX7 => dx7::voice_index(knob(dx7::P_BANK), knob(dx7::P_PATCH)),
        InstrumentType::Jupiter8 => jupiter::patch_index(knob(jupiter::P_PATCH)),
        InstrumentType::Juno60 => juno::patch_index(knob(juno::P_PATCH)),
        InstrumentType::Juno106 => j106::patch_index(knob(j106::P_PATCH)),
        InstrumentType::Synth => synth::patch_index(knob(synth::P_PATCH)),
        InstrumentType::Odyssey => odyssey::patch_index(knob(odyssey::P_PATCH)),
        InstrumentType::LittlePhatty => phatty::patch_index(knob(phatty::P_PATCH)),
        InstrumentType::Rhodes => rhodes::patch_index(knob(rhodes::P_PATCH)),
        InstrumentType::B3 => organ::patch_index(knob(organ::P_PATCH)),
        InstrumentType::Cs80 => cs80::patch_index(knob(cs80::P_PATCH)),
        InstrumentType::Wavetable => wavetable::bank::patch_index(knob(wavetable::panel::P_PATCH)),
        _ => return None,
    })
}

/// Point the panel's selectors at program `at`. The selectors only: the
/// caller loads the panel they name.
fn select(instrument: InstrumentType, params: &mut [f32], at: usize) {
    let mut put = |index: usize, value: f32| {
        if let Some(slot) = params.get_mut(index) {
            *slot = value;
        }
    };
    match instrument {
        InstrumentType::Prophet6 => {
            let (bank, program) = prophet6::program_knobs(at);
            put(prophet6::P_BANK, bank);
            put(prophet6::P_PROGRAM, program);
        }
        InstrumentType::Teo5 => {
            let (bank, program) = teo5::program_knobs(at);
            put(teo5::P_BANK, bank);
            put(teo5::P_PROGRAM, program);
        }
        InstrumentType::DX7 => {
            let (bank, patch) = dx7::voice_knobs(at);
            put(dx7::P_BANK, bank);
            put(dx7::P_PATCH, patch);
        }
        InstrumentType::Jupiter8 => put(jupiter::P_PATCH, jupiter::patch_knob(at)),
        InstrumentType::Juno60 => put(juno::P_PATCH, juno::patch_knob(at)),
        InstrumentType::Juno106 => put(j106::P_PATCH, j106::patch_knob(at)),
        InstrumentType::Synth => put(synth::P_PATCH, synth::patch_knob(at)),
        InstrumentType::Odyssey => put(odyssey::P_PATCH, odyssey::patch_knob(at)),
        InstrumentType::LittlePhatty => put(phatty::P_PATCH, phatty::patch_knob(at)),
        InstrumentType::Rhodes => put(rhodes::P_PATCH, rhodes::patch_knob(at)),
        InstrumentType::B3 => put(organ::P_PATCH, organ::patch_knob(at)),
        InstrumentType::Cs80 => put(cs80::P_PATCH, cs80::patch_knob(at)),
        InstrumentType::Wavetable => put(wavetable::panel::P_PATCH, wavetable::bank::patch_knob(at)),
        _ => {}
    }
}

/// A press on control `param` of `params`, when it is a program or bank
/// control: the selectors moved by the rule above and the program they
/// land on loaded. `false`, and nothing touched, for any other control.
///
/// The one door every way of turning a program goes through — the keys,
/// the mouse and the Deck all press them — so no instrument steps its
/// programs differently from another.
pub fn step(instrument: InstrumentType, params: &mut [f32], param: usize, up: bool, coarse: bool) -> bool {
    let (Some(turn), Some(sizes), Some(at)) =
        (turn(instrument, param, up, coarse), banks(instrument), selected(instrument, params))
    else {
        return false;
    };
    select(instrument, params, turned(sizes, at, turn));
    crate::discrete::reload_panel_for_selector(instrument, params, param);
    true
}

/// Whether the program control's own labels say nothing of where in the
/// bank the program is. The Jupiter, the Junos and the phosphor synth lead
/// with their own numbers, `34 BRASS`, `A11 BRASS`, `A.72`; the rest are
/// names alone, and a number typed into their program control is a place
/// in the bank.
#[must_use]
pub fn unnumbered(instrument: InstrumentType) -> bool {
    !matches!(
        instrument,
        InstrumentType::Jupiter8 | InstrumentType::Juno60 | InstrumentType::Juno106 | InstrumentType::Synth
    )
}

/// The number the instrument gives the first program of a bank: the
/// Prophet-6 counts from 0, as its own display does; the rest from 1.
fn first_number(instrument: InstrumentType) -> usize {
    usize::from(instrument != InstrumentType::Prophet6)
}

/// What the program control is called on the panel, in its eight-column
/// name: the program's number in its bank — `prog 07` — on the
/// instruments whose labels carry no number, so the label keeps every
/// column for the name. The TEO-5 says the program's category in place of
/// `prog` (`07 lead`), which its banks, not being sorted by it, say
/// nowhere else, and the wavetable synth its own (`03 bass`), its list
/// being one bank. `None` for every other control and instrument.
#[must_use]
pub fn name(instrument: InstrumentType, params: &[f32], param: usize) -> Option<String> {
    if !is_program(instrument, param) || !unnumbered(instrument) {
        return None;
    }
    let at = selected(instrument, params)?;
    let (_, slot) = locate(banks(instrument)?, at);
    let number = slot + first_number(instrument);
    Some(match instrument {
        InstrumentType::Teo5 => format!("{number:02} {}", teo5::program_tag(at)),
        InstrumentType::Wavetable => format!("{number:02} {}", wavetable::bank::category(at)),
        _ => format!("prog {number:02}"),
    })
}

/// The program control's knob position for program `number` of the bank
/// the panel is on, as the instrument numbers them — what a number typed
/// into the control means: the place in the bank, never an amount. `None`
/// where the instrument's labels carry their own numbers (a number typed
/// there is matched against them), and past the end of the bank.
#[must_use]
pub fn knob_for_number(instrument: InstrumentType, params: &[f32], param: usize, number: usize) -> Option<f32> {
    if !is_program(instrument, param) || !unnumbered(instrument) {
        return None;
    }
    let sizes = banks(instrument)?;
    let (bank, _) = locate(sizes, selected(instrument, params)?);
    let slot = number.checked_sub(first_number(instrument)).filter(|&slot| slot < sizes[bank])?;
    let mut moved = params.to_vec();
    select(instrument, &mut moved, sizes[..bank].iter().sum::<usize>() + slot);
    moved.get(param).copied()
}

#[cfg(test)]
mod tests;
