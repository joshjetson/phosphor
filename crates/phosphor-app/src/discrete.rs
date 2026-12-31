//! Discrete controls: the knobs that pick a thing rather than set a level.
//!
//! A drum kit, a factory patch, a cartridge, a waveform switch. Every one of
//! them is stored in `synth_params` as a normalised `f32` like every other
//! control, and the instrument turns that fraction into a position by
//! multiplying by the number of positions it has.
//!
//! Which means the fraction only names a thing *as long as the count does not
//! change*. It has changed twice: the drum rack went from ten kits to fifteen
//! and the Jupiter from 42 patches to 64, and both times every session saved
//! before the change reopened on a different instrument — the 909 became the
//! 707, and a Jupiter patch moved two thirds of the way down the bank. Nobody
//! notices at load time, because a drum kit that is not the one you left is
//! still a drum kit.
//!
//! So sessions store these controls by *position* instead, and this module is
//! the conversion. See [`index_of`] and [`knob_at`].
//!
//! ## How the positions are found
//!
//! Every instrument already answers two questions about its own panel:
//! `is_discrete(index)` — is this a selector — and `step_discrete(index,
//! value, up)` — where is the next position. Nothing exposes the *count*, and
//! rather than add a sixth spelling of that to five modules, this walks the
//! control with the instrument's own stepping function: down until it stops
//! moving, then up, counting, until it stops moving again.
//!
//! That makes the position numbering what the player sees when they hold
//! the key down, and it needs nothing from an instrument that it does not
//! already publish. The one difference is the drum rack's three retired
//! kits: a keypress steps past them, but the walk still counts their slots,
//! so that no kit after them is renumbered under a saved song. See
//! [`retire`].

use crate::state::InstrumentType;

/// A ceiling on how far a selector will be walked.
///
/// The longest in the project is the CS-80's patch knob, some seven hundred
/// positions through all its banks (a test holds it under this), and the
/// widest thing this could ever reasonably be is a bank of a few hundred
/// more. It exists so that an instrument whose
/// stepping function does not converge cannot hang the save.
const MAX_POSITIONS: usize = 1_024;

/// Whether `param` picks a thing rather than sets a level.
#[must_use]
pub fn is_discrete(instrument: InstrumentType, param: usize) -> bool {
    match instrument {
        InstrumentType::Synth => phosphor_dsp::synth::is_discrete(param),
        InstrumentType::Sampler => phosphor_dsp::sampler::is_discrete(param),
        InstrumentType::DrumRack => phosphor_dsp::drum_rack::is_discrete(param),
        InstrumentType::DX7 => phosphor_dsp::dx7::is_discrete(param),
        InstrumentType::Jupiter8 => phosphor_dsp::jupiter::is_discrete(param),
        InstrumentType::Odyssey => phosphor_dsp::odyssey::is_discrete(param),
        InstrumentType::Juno60 => phosphor_dsp::juno::is_discrete(param),
        InstrumentType::Juno106 => phosphor_dsp::juno::j106::is_discrete(param),
        InstrumentType::Rhodes => phosphor_dsp::rhodes::is_discrete(param),
        InstrumentType::LittlePhatty => phosphor_dsp::phatty::is_discrete(param),
        InstrumentType::Prophet6 => phosphor_dsp::prophet6::is_discrete(param),
        InstrumentType::Teo5 => phosphor_dsp::teo5::is_discrete(param),
        InstrumentType::B3 => phosphor_dsp::organ::is_discrete(param),
        InstrumentType::Cs80 => phosphor_dsp::cs80::is_discrete(param),
        InstrumentType::Wavetable => phosphor_dsp::wavetable::panel::is_discrete(param),
        // The sequencer has no plugin panel at all: its controls are pattern
        // data, edited through `SeqOp`, and the panel the clip view shows on
        // one of its tracks belongs to the child instrument.
        // An external synth has no panel of knobs here at all.
        // A Dream Synth's controls are whole numbers it steps itself.
        InstrumentType::Sequencer | InstrumentType::External | InstrumentType::Dream => false,
        // A plugin says which of its controls are stepped.
        InstrumentType::Plugin(id) => crate::plugins::steps(id, param) > 1,
    }
}

/// The knob position a keypress moves `value` to: one step up or down, or
/// `value` unchanged when `param` is not a selector or the knob is already
/// at the end. The drum rack's kit knob steps past its retired kits.
#[must_use]
pub fn step(instrument: InstrumentType, param: usize, value: f32, up: bool) -> f32 {
    match instrument {
        InstrumentType::DrumRack => phosphor_dsp::drum_rack::step_played(param, value, up),
        _ => walk(instrument, param, value, up),
    }
}

/// How many notches a continuous control's travel is stepped in by the
/// keys — an organ drawbar's eight positions, a split point's semitones —
/// or `None` for a control the keys move by a fraction of its travel.
///
/// Not a selector: the value is stored as it is, so a drawbar a learned
/// fader left part way is saved part way, where a selector would be saved
/// as its nearest position.
#[must_use]
pub fn notches(instrument: InstrumentType, param: usize) -> Option<u16> {
    match instrument {
        InstrumentType::B3 => phosphor_dsp::organ::notches(param),
        InstrumentType::Wavetable => phosphor_dsp::wavetable::panel::notches(param),
        _ => None,
    }
}

/// `value` moved `by` notches of `count` up (positive) or down. A value
/// between two notches goes to the next one in the direction of travel, and
/// every answer is exactly `n / count`, so a stepped control lands on the
/// same bits its defaults were written with.
#[must_use]
pub fn step_notches(value: f32, count: u16, by: i32) -> f32 {
    // A value within a thousandth of a notch counts as on it, so rounding in
    // whatever wrote it cannot make a press skip one.
    const ON: f32 = 1.0e-3;
    if by == 0 || count == 0 {
        return value;
    }
    let at = value.clamp(0.0, 1.0) * f32::from(count);
    let from = if by > 0 { (at + ON).floor() } else { (at - ON).ceil() };
    (from + by as f32).clamp(0.0, f32::from(count)) / f32::from(count)
}

/// One position up or down, through every position the selector has —
/// the retired drum kits' slots included, because [`positions`] numbers
/// what sessions store with this walk and those slots keep their numbers.
fn walk(instrument: InstrumentType, param: usize, value: f32, up: bool) -> f32 {
    match instrument {
        InstrumentType::Synth => phosphor_dsp::synth::step_discrete(param, value, up),
        InstrumentType::Sampler => phosphor_dsp::sampler::step_discrete(param, value, up),
        InstrumentType::DrumRack => phosphor_dsp::drum_rack::step_discrete(param, value, up),
        InstrumentType::DX7 => phosphor_dsp::dx7::step_discrete(param, value, up),
        InstrumentType::Jupiter8 => phosphor_dsp::jupiter::step_discrete(param, value, up),
        InstrumentType::Odyssey => phosphor_dsp::odyssey::step_discrete(param, value, up),
        InstrumentType::Juno60 => phosphor_dsp::juno::step_discrete(param, value, up),
        InstrumentType::Juno106 => phosphor_dsp::juno::j106::step_discrete(param, value, up),
        InstrumentType::Rhodes => phosphor_dsp::rhodes::step_discrete(param, value, up),
        InstrumentType::LittlePhatty => {
            phosphor_dsp::phatty::step_discrete(param, value, up)
        }
        InstrumentType::Prophet6 => phosphor_dsp::prophet6::step_discrete(param, value, up),
        InstrumentType::Teo5 => phosphor_dsp::teo5::step_discrete(param, value, up),
        InstrumentType::B3 => phosphor_dsp::organ::step_discrete(param, value, up),
        InstrumentType::Cs80 => phosphor_dsp::cs80::step_discrete(param, value, up),
        InstrumentType::Wavetable => phosphor_dsp::wavetable::panel::step_discrete(param, value, up),
        InstrumentType::Sequencer | InstrumentType::External | InstrumentType::Dream => value,
        InstrumentType::Plugin(id) => crate::plugins::step(id, param, value, up),
    }
}

// ── The selector that carries a whole panel ──

/// Whether moving `param` loads a whole new panel rather than one value.
///
/// Index 0 on the instruments whose factory patch *is* their front panel, and
/// two controls on the two whose factory set is a bank and a program: moving
/// either of those names a different program, so either one reloads. Four
/// instruments select nothing from the front panel and say so here — the DX7
/// and the drum rack keep the chosen voice inside the plugin and leave the
/// panel's controls alone, the sampler's knob 0 is an output level, and the
/// sequencer has no panel of its own.
///
/// The sampler's arm is the one worth naming twice: it used to fall through
/// to "index 0 reloads", so turning a sampler's level rewrote its two globals
/// out of the phosphor synth's patch table.
#[must_use]
pub fn is_preset_selector(instrument: InstrumentType, param: usize) -> bool {
    match instrument {
        InstrumentType::Prophet6 => {
            param == phosphor_dsp::prophet6::P_PROGRAM
                || param == phosphor_dsp::prophet6::P_BANK
        }
        InstrumentType::Teo5 => {
            param == phosphor_dsp::teo5::P_PROGRAM || param == phosphor_dsp::teo5::P_BANK
        }
        InstrumentType::Synth
        | InstrumentType::Jupiter8
        | InstrumentType::Odyssey
        | InstrumentType::Juno60
        | InstrumentType::Juno106
        | InstrumentType::Rhodes
        | InstrumentType::LittlePhatty
        | InstrumentType::B3
        | InstrumentType::Cs80
        | InstrumentType::Wavetable => param == 0,
        // A plugin's programs live inside it, behind its saved state.
        InstrumentType::Sampler
        | InstrumentType::DrumRack
        | InstrumentType::DX7
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => false,
    }
}

/// Load the panel the selector at `param` now names, over `params` in place.
///
/// `true` when the block was rewritten, which is the caller's cue to send
/// every value to the audio thread: half a patch is a sound nobody chose.
///
/// One door, because there are two panels that need it — the track's own, and
/// the one source mode borrows for the instrument in a sampler's slot — and a
/// second copy of this match is a second place to forget an instrument.
///
/// The write is a zip and every read is a `get`, so a block that is shorter
/// than the instrument's panel (a session saved before a bank grew) cannot
/// index off the end of itself either way.
pub fn reload_panel_for_selector(
    instrument: InstrumentType,
    params: &mut [f32],
    param: usize,
) -> bool {
    if !is_preset_selector(instrument, param) {
        return false;
    }
    let at = |index: usize| params.get(index).copied().unwrap_or(0.0);
    let loaded: Vec<f32> = match instrument {
        InstrumentType::Synth => {
            phosphor_dsp::synth::PhosphorSynth::params_for_patch(at(param)).to_vec()
        }
        InstrumentType::Jupiter8 => {
            phosphor_dsp::jupiter::Jupiter8Synth::params_for_patch(at(param)).to_vec()
        }
        InstrumentType::Odyssey => {
            phosphor_dsp::odyssey::OdysseySynth::params_for_patch(at(param)).to_vec()
        }
        InstrumentType::Juno60 => {
            phosphor_dsp::juno::Juno60Synth::params_for_patch(at(param)).to_vec()
        }
        // The 106 keeps its performance controls (assign, portamento, the
        // bender) through a patch change, as the instrument does.
        InstrumentType::Juno106 => {
            phosphor_dsp::juno::j106::params_for_patch_keeping(at(param), params).to_vec()
        }
        InstrumentType::Rhodes => {
            phosphor_dsp::rhodes::RhodesPiano::params_for_patch(at(param)).to_vec()
        }
        // The organ keeps the Leslie's speed, the expression pedal and how
        // the keys are routed through a change of registration.
        InstrumentType::B3 => phosphor_dsp::organ::params_for_patch_keeping(at(param), params).to_vec(),
        // The CS-80 keeps the player's TUNE, VOLUME, bend lever and drift
        // through a patch change.
        InstrumentType::Cs80 => phosphor_dsp::cs80::params_for_patch_keeping(at(param), params).to_vec(),
        // The wavetable's patch is the whole panel.
        InstrumentType::Wavetable => phosphor_dsp::wavetable::bank::params_for_patch(at(param)).to_vec(),
        InstrumentType::LittlePhatty => {
            phosphor_dsp::phatty::LittlePhatty::params_for_patch(at(param)).to_vec()
        }
        InstrumentType::Prophet6 => phosphor_dsp::prophet6::params_for_program(
            at(phosphor_dsp::prophet6::P_BANK),
            at(phosphor_dsp::prophet6::P_PROGRAM),
        )
        .to_vec(),
        InstrumentType::Teo5 => phosphor_dsp::teo5::params_for_program(
            at(phosphor_dsp::teo5::P_BANK),
            at(phosphor_dsp::teo5::P_PROGRAM),
        )
        .to_vec(),
        // Unreachable behind the guard above, and spelled out rather than
        // caught by a wildcard so that an instrument added to the rack has to
        // answer this question on its way in.
        InstrumentType::Sampler
        | InstrumentType::DrumRack
        | InstrumentType::DX7
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => return false,
    };
    for (slot, value) in params.iter_mut().zip(loaded) {
        *slot = value;
    }
    true
}

/// Every position of a selector, in order, as knob values.
///
/// `None` when `param` is not a selector. Never empty otherwise.
#[must_use]
pub fn positions(instrument: InstrumentType, param: usize) -> Option<Vec<f32>> {
    if !is_discrete(instrument, param) {
        return None;
    }

    // Down to the bottom. Starting from 0.0 rather than from the caller's
    // value so that the walk is the same every time and cannot be biased by a
    // knob that arrived out of range.
    let mut knob = 0.0f32;
    for _ in 0..MAX_POSITIONS {
        let down = walk(instrument, param, knob, false);
        if down == knob {
            break;
        }
        knob = down;
    }

    let mut found = vec![knob];
    for _ in 0..MAX_POSITIONS {
        let up = walk(instrument, param, knob, true);
        if up == knob {
            break;
        }
        knob = up;
        found.push(knob);
    }
    Some(found)
}

/// Which position `value` selects, counting from zero.
///
/// The nearest position, which for the five instruments that lay their steps
/// out as bucket centres is exactly the step the instrument itself reads —
/// the boundary between two centres is the boundary between two buckets.
#[must_use]
pub fn index_of(instrument: InstrumentType, param: usize, value: f32) -> Option<usize> {
    Some(nearest(&positions(instrument, param)?, value))
}

/// The entry of `found` — a selector's [`positions`] — nearest `value`.
#[must_use]
pub fn nearest(found: &[f32], value: f32) -> usize {
    let mut best = 0;
    let mut best_distance = f32::INFINITY;
    for (i, knob) in found.iter().enumerate() {
        // NaN never compares less than anything, so a knob that arrived as one
        // lands on position zero rather than on whatever it was last compared
        // against.
        let distance = (knob - value).abs();
        if distance < best_distance {
            best = i;
            best_distance = distance;
        }
    }
    best
}

/// The positions a player can reach: [`positions`] less the drum rack's
/// retired kits. What a hardware knob learned onto a selector sweeps, so its
/// travel lands only on what the keys can choose.
#[must_use]
pub fn played_positions(instrument: InstrumentType, param: usize) -> Option<Vec<f32>> {
    let mut found = positions(instrument, param)?;
    if instrument == InstrumentType::DrumRack && param == phosphor_dsp::drum_rack::P_KIT {
        found.retain(|&knob| phosphor_dsp::drum_rack::retired_kit(knob).is_none());
    }
    Some(found)
}

/// The knob position that selects `index`, clamped to the last one when the
/// bank has fewer entries than it did.
#[must_use]
pub fn knob_at(instrument: InstrumentType, param: usize, index: usize) -> Option<f32> {
    let found = positions(instrument, param)?;
    found.get(index).or_else(|| found.last()).copied()
}

/// The retired drum kit a panel's kit knob points at, by name, or `None`
/// when it points at one the rack plays — or is not a drum rack's panel.
#[must_use]
pub fn retired(instrument: InstrumentType, params: &[f32]) -> Option<&'static str> {
    use phosphor_dsp::drum_rack;
    if instrument != InstrumentType::DrumRack {
        return None;
    }
    drum_rack::retired_kit(*params.get(drum_rack::P_KIT)?)
}

/// Put a panel whose kit knob points at a retired kit on the kit that plays
/// its part, and name the kit it was on. The one door every road to a panel
/// goes through — a session's tracks (a step sequencer's drum child is its
/// track's panel), a preset, a knob set from outside — so a retired kit is
/// never what the knob shows or what is saved.
pub fn retire(instrument: InstrumentType, params: &mut [f32]) -> Option<&'static str> {
    use phosphor_dsp::drum_rack;
    let name = retired(instrument, params)?;
    params[drum_rack::P_KIT] = drum_rack::kit_knob(drum_rack::STAND_IN.index());
    Some(name)
}

/// The one line a load shows when [`retire`] moved panels off retired kits,
/// each kit named once: `jazz kit retired · LinnDrum plays its part`. Sixty
/// columns at most, all three named. "LinnDrum" is `drum_rack::STAND_IN`
/// spelled out, as in `session_load`'s log line.
#[must_use]
pub fn retired_note(kits: &[&str]) -> Option<String> {
    match kits {
        [] => None,
        [one] => Some(format!("{one} kit retired \u{b7} LinnDrum plays its part")),
        many => Some(format!("{} kits retired \u{b7} LinnDrum plays their parts", many.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::{
        drum_rack, dx7, jupiter, juno, odyssey, phatty, prophet6, rhodes, synth, teo5,
    };

    /// Every instrument's selectors, walked with that instrument's own
    /// stepping, come out at the counts the instrument publishes.
    #[test]
    fn the_walk_finds_every_position() {
        assert_eq!(
            positions(InstrumentType::DrumRack, drum_rack::P_KIT).unwrap().len(),
            drum_rack::KIT_COUNT
        );
        assert_eq!(
            positions(InstrumentType::Jupiter8, jupiter::P_PATCH).unwrap().len(),
            jupiter::PATCH_COUNT
        );
        assert_eq!(
            positions(InstrumentType::Juno60, juno::P_PATCH).unwrap().len(),
            juno::PATCH_COUNT
        );
        assert_eq!(
            positions(InstrumentType::Odyssey, odyssey::P_PATCH).unwrap().len(),
            odyssey::PATCH_COUNT
        );
        assert_eq!(
            positions(InstrumentType::Rhodes, rhodes::P_PATCH).unwrap().len(),
            rhodes::PATCH_COUNT
        );
        assert_eq!(
            positions(InstrumentType::LittlePhatty, phatty::P_PATCH).unwrap().len(),
            phatty::PATCH_COUNT
        );
        // The longest walk: every patch of the CS-80's banks, inside the
        // ceiling with room to grow.
        let cs80 = positions(InstrumentType::Cs80, phosphor_dsp::cs80::P_PATCH).unwrap().len();
        assert_eq!(cs80, phosphor_dsp::cs80::PATCH_COUNT);
        assert!(cs80 < MAX_POSITIONS);
        // Its velocity sensitivity is the instrument's own -8..+8, seventeen
        // positions, which is the second longest selector in the project.
        assert_eq!(
            positions(InstrumentType::LittlePhatty, phatty::P_VEL_SENS).unwrap().len(),
            17
        );
        assert_eq!(
            positions(InstrumentType::DX7, dx7::P_BANK).unwrap().len(),
            dx7::BANK_COUNT
        );
        // The Prophet-6's two selectors multiply out to its whole factory set,
        // and its program knob is the longest preset selector in the project
        // at a hundred positions — well inside MAX_POSITIONS, which is what
        // stops the walk from being a save-time hang.
        assert_eq!(
            positions(InstrumentType::Prophet6, prophet6::P_BANK).unwrap().len(),
            prophet6::BANK_COUNT
        );
        let programs = positions(InstrumentType::Prophet6, prophet6::P_PROGRAM).unwrap().len();
        assert_eq!(programs, prophet6::PROGRAMS_PER_BANK);
        assert_eq!(programs * prophet6::BANK_COUNT, prophet6::PROGRAM_COUNT);
        // Its effect-B type selector is a ten-position list, and its bend
        // range a thirteen-position one.
        assert_eq!(positions(InstrumentType::Prophet6, prophet6::P_FXB_TYPE).unwrap().len(), 10);
        assert_eq!(positions(InstrumentType::Prophet6, prophet6::P_BEND_RANGE).unwrap().len(), 13);
        // The TEO-5's two selectors are sixteen by sixteen, and its panel
        // carries the longest selector list in the project: sixty-five
        // modulation destinations, on each of nineteen controls.
        assert_eq!(
            positions(InstrumentType::Teo5, teo5::P_BANK).unwrap().len(),
            teo5::BANK_COUNT
        );
        let programs = positions(InstrumentType::Teo5, teo5::P_PROGRAM).unwrap().len();
        assert_eq!(programs, teo5::PROGRAMS_PER_BANK);
        assert_eq!(programs * teo5::BANK_COUNT, teo5::PROGRAM_COUNT);
        assert_eq!(positions(InstrumentType::Teo5, teo5::P_L1_DEST).unwrap().len(), 65);
        assert_eq!(positions(InstrumentType::Teo5, teo5::P_MOD).unwrap().len(), 20);
        assert_eq!(positions(InstrumentType::Teo5, teo5::P_MOD + 2).unwrap().len(), 65);
        assert!(positions(InstrumentType::Teo5, teo5::P_MOD + 1).is_none());
        // The DX7's two selectors multiply out to its whole factory set.
        let patches = positions(InstrumentType::DX7, dx7::P_PATCH).unwrap().len();
        assert_eq!(patches * dx7::BANK_COUNT, dx7::VOICE_COUNT);
        assert_eq!(
            positions(InstrumentType::Synth, synth::P_PATCH).unwrap().len(),
            synth::PATCH_COUNT
        );
        // The sampler's panel has no selectors at all: both of its
        // globals are faders, and a knob 0 that walked like the synth's
        // patch selector was the old aliasing bug.
        assert!(positions(InstrumentType::Sampler, 0).is_none());
        assert!(positions(InstrumentType::Sampler, 1).is_none());
        // Its coarse tune is the longest selector in the project: 49
        // positions, two octaves either way in semitones.
        assert_eq!(positions(InstrumentType::Synth, synth::P_A_TUNE).unwrap().len(), 49);
        // ...and a fader is still a fader.
        assert!(positions(InstrumentType::Synth, synth::P_CUTOFF).is_none());
    }

    /// The round trip that the session format depends on: a knob position
    /// names a step, and that step names the same knob position back.
    #[test]
    fn a_position_round_trips_through_its_index() {
        for instrument in InstrumentType::ALL {
            let count = crate::preset::param_count(*instrument);
            for param in 0..count {
                if !is_discrete(*instrument, param) {
                    assert!(index_of(*instrument, param, 0.5).is_none());
                    continue;
                }
                let found = positions(*instrument, param).unwrap();
                for (i, knob) in found.iter().enumerate() {
                    assert_eq!(
                        index_of(*instrument, param, *knob),
                        Some(i),
                        "{instrument:?} param {param} position {i} ({knob})"
                    );
                    assert_eq!(knob_at(*instrument, param, i), Some(*knob));
                }
                // Past the end is the last position, not a panic and not a
                // wrap round to the first.
                assert_eq!(
                    knob_at(*instrument, param, found.len() + 100),
                    found.last().copied()
                );
            }
        }
    }

    /// Which control carries a whole panel, spelled out per instrument.
    ///
    /// The sampler's two are the entries that matter: its knob 0 is an output
    /// level, and the rule that said "index 0 reloads" rewrote a sampler's
    /// globals out of the phosphor synth's patch table.
    #[test]
    fn only_a_preset_selector_carries_a_whole_panel() {
        use InstrumentType as I;
        assert!(is_preset_selector(I::Synth, synth::P_PATCH));
        assert!(is_preset_selector(I::Juno60, juno::P_PATCH));
        assert!(is_preset_selector(I::Rhodes, rhodes::P_PATCH));
        assert!(is_preset_selector(I::Jupiter8, jupiter::P_PATCH));
        assert!(is_preset_selector(I::Odyssey, odyssey::P_PATCH));
        assert!(is_preset_selector(I::LittlePhatty, phatty::P_PATCH));
        // Two controls each, because their factory set is a bank and a
        // program and moving either names a different program.
        assert!(is_preset_selector(I::Prophet6, prophet6::P_PROGRAM));
        assert!(is_preset_selector(I::Prophet6, prophet6::P_BANK));
        assert!(is_preset_selector(I::Teo5, teo5::P_PROGRAM));
        assert!(is_preset_selector(I::Teo5, teo5::P_BANK));

        // Never a fader.
        assert!(!is_preset_selector(I::Juno60, juno::P_CUTOFF));
        assert!(!is_preset_selector(I::Prophet6, prophet6::P_LP_CUTOFF));
        // Never the sampler, whose knob 0 is a level.
        assert!(!is_preset_selector(I::Sampler, 0));
        assert!(!is_preset_selector(I::Sampler, 1));
        // And not the two whose chosen voice lives inside the plugin: the
        // panel's controls are theirs either way, so reloading it would
        // throw away numbers the patch never set.
        assert!(!is_preset_selector(I::DX7, dx7::P_PATCH));
        assert!(!is_preset_selector(I::DrumRack, drum_rack::P_KIT));
        assert!(!is_preset_selector(I::Sequencer, 0));
    }

    /// The reload rewrites the block it is handed, and cannot be made to
    /// panic by a block that is the wrong length — a session file is a text
    /// file somebody can edit, and a bank that grew leaves short blocks
    /// behind.
    #[test]
    fn a_reload_fills_the_block_it_is_given_and_no_more() {
        let mut panel = rhodes::PARAM_DEFAULTS.to_vec();
        panel[rhodes::P_PATCH] = knob_at(InstrumentType::Rhodes, rhodes::P_PATCH, 5).unwrap();
        assert!(reload_panel_for_selector(InstrumentType::Rhodes, &mut panel, rhodes::P_PATCH));
        let want = rhodes::RhodesPiano::params_for_patch(panel[rhodes::P_PATCH]);
        assert_eq!(panel, want.to_vec());

        // A fader reloads nothing and moves nothing.
        let mut untouched = panel.clone();
        assert!(!reload_panel_for_selector(
            InstrumentType::Rhodes,
            &mut untouched,
            rhodes::P_VOICING
        ));
        assert_eq!(untouched, panel);

        // Short blocks: written as far as they go, read with `get`, and
        // never indexed off the end. The Prophet-6 is the pessimistic case —
        // its program is two controls, and a one-value block is missing one
        // of them.
        let mut short = vec![0.5, 0.25, 0.75];
        assert!(reload_panel_for_selector(InstrumentType::Rhodes, &mut short, 0));
        assert_eq!(short.len(), 3);
        let mut tiny = vec![0.5];
        assert!(reload_panel_for_selector(InstrumentType::Prophet6, &mut tiny, 0));
        assert_eq!(tiny.len(), 1);
        let mut empty: Vec<f32> = Vec::new();
        assert!(reload_panel_for_selector(InstrumentType::Teo5, &mut empty, 0));
        assert!(empty.is_empty());

        // And the instruments that select nothing from the front panel keep
        // their numbers, whichever control is asked about.
        let mut sampler = phosphor_dsp::sampler::PARAM_DEFAULTS.to_vec();
        for index in 0..sampler.len() {
            assert!(!reload_panel_for_selector(InstrumentType::Sampler, &mut sampler, index));
        }
        assert_eq!(sampler, phosphor_dsp::sampler::PARAM_DEFAULTS.to_vec());
    }

    /// The defect this whole module exists for, played out on the control it
    /// happened to: a kit chosen when there were ten of them still names that
    /// kit when there are fifteen.
    #[test]
    fn an_index_survives_the_bank_growing() {
        // What a session saved against a ten-kit rack would have stored: the
        // 909 is position 1 of 10, which is the fraction 0.15.
        let ten_kit_knob = 1.5 / 10.0;
        let fifteen_kit_knob =
            knob_at(InstrumentType::DrumRack, drum_rack::P_KIT, 1).unwrap();

        // The fraction, reread against the kits there are now, is another
        // kit — which one depends on how many there are.
        assert_ne!(drum_rack::discrete_label(drum_rack::P_KIT, ten_kit_knob), Some("909"));
        // The index is still the 909.
        assert_eq!(
            drum_rack::discrete_label(drum_rack::P_KIT, fifteen_kit_knob),
            Some("909")
        );
    }

    /// A preset on a retired kit — stored by position, or as a version 1
    /// fraction alone — loads on LinnDrum and names the kit it was on.
    #[test]
    fn a_preset_on_a_retired_kit_loads_on_linndrum() {
        use crate::preset::PresetFile;
        let drums = InstrumentType::DrumRack;
        let linn = drum_rack::kit_knob(drum_rack::STAND_IN.index());
        for (slot, name) in [(15, "jazz"), (16, "funk"), (17, "studio")] {
            let mut bank = PresetFile::new(drums);
            bank.store("old", drums, &drum_rack::PARAM_DEFAULTS).unwrap();
            let preset = &mut bank.presets[0];
            preset.params[drum_rack::P_KIT] = drum_rack::kit_knob(slot);
            for selector in &mut preset.discrete {
                selector.index = slot;
            }
            let loaded = bank.params_at(0, drums, drum_rack::PARAM_COUNT).unwrap().unwrap();
            assert_eq!(loaded.params[drum_rack::P_KIT], linn, "{name} by position");
            assert_eq!(loaded.retired_kit, Some(name));
            assert!(loaded.clamped.is_empty());

            let preset = &mut bank.presets[0];
            preset.version = 1;
            preset.discrete.clear();
            let loaded = bank.params_at(0, drums, drum_rack::PARAM_COUNT).unwrap().unwrap();
            assert_eq!(loaded.params[drum_rack::P_KIT], linn, "{name} by fraction");
            assert_eq!(loaded.retired_kit, None, "a fraction predates the retired kits");
            assert!(loaded.legacy_selectors, "so the older format's note is the one said");
        }
        // Anything else loads as it always did, with nothing to say.
        let mut panel = drum_rack::PARAM_DEFAULTS.to_vec();
        assert_eq!(retire(drums, &mut panel), None);
        assert_eq!(panel, drum_rack::PARAM_DEFAULTS.to_vec());
        let mut juno = phosphor_dsp::juno::PARAM_DEFAULTS.to_vec();
        juno[0] = drum_rack::kit_knob(15);
        assert_eq!(retire(InstrumentType::Juno60, &mut juno), None, "only a drum rack has kits");
    }

    /// A learned hardware knob sweeps only the kits the keys reach: the kit
    /// knob's played positions skip the three retired slots, and every other
    /// selector's are all of its positions.
    #[test]
    fn a_learned_knob_sweeps_only_the_kits_the_keys_reach() {
        let played = played_positions(InstrumentType::DrumRack, drum_rack::P_KIT).unwrap();
        let labels: Vec<_> =
            played.iter().map(|&k| drum_rack::discrete_label(drum_rack::P_KIT, k).unwrap()).collect();
        let reached: Vec<_> = drum_rack::knob_kits().map(|k| drum_rack::KIT_LABELS[k]).collect();
        assert_eq!(labels, reached);
        assert_eq!(&labels[14..16], ["cr-78", "basement"]);
        assert_eq!(
            played_positions(InstrumentType::Juno60, phosphor_dsp::juno::P_PATCH),
            positions(InstrumentType::Juno60, phosphor_dsp::juno::P_PATCH)
        );
        assert!(played_positions(InstrumentType::DrumRack, drum_rack::P_BD_LEVEL).is_none());
    }

    /// Every built-in panel a session can hold — the defaults and every
    /// factory sound — the way its selectors are written and read back.
    fn every_panel() -> Vec<(InstrumentType, Vec<f32>)> {
        InstrumentType::ALL
            .iter()
            .filter(|i| **i != InstrumentType::Sequencer)
            .flat_map(|&i| {
                let sounds = crate::factory::sounds(i).into_iter().map(|s| s.params);
                std::iter::once(crate::preset::defaults(i)).chain(sounds).map(move |p| (i, p))
            })
            .collect()
    }

    /// A selector opens exactly where it was saved. A fresh panel's kit or
    /// patch knob sits at 0.0, which selects the first position without
    /// being its centre; reading the stored position back used to move it
    /// to the centre, so the first reopen rewrote the file. The knob that
    /// comes back is the same `f32`, so the instrument picks the same kit or
    /// patch from it.
    #[test]
    fn a_selector_opens_exactly_where_it_was_saved() {
        for (instrument, saved) in every_panel() {
            let stored = crate::session::selectors_of(instrument, &saved);
            let mut opened = saved.clone();
            let clamped = crate::session::apply_selectors(instrument, &mut opened, &stored);
            assert!(clamped.is_empty());
            let bits = |p: &[f32]| p.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&opened), bits(&saved), "{instrument:?} moved a knob on open");
        }
        // The case that showed it: a new drum track is the 808 at 0.0, and
        // it is the 808 at 0.0 after an open.
        let mut kit = vec![0.0];
        let stored = [crate::session::SessionSelector { param: drum_rack::P_KIT, index: 0 }];
        crate::session::apply_selectors(InstrumentType::DrumRack, &mut kit, &stored);
        assert_eq!(kit, [0.0]);
        assert_eq!(drum_rack::discrete_label(drum_rack::P_KIT, 0.0), Some("808"));
    }

    /// A knob whose fraction names a different position than the one stored
    /// — a session from before the bank grew — is still moved to the stored
    /// one: keeping a knob as saved is only for a knob already pointing there.
    #[test]
    fn a_knob_from_a_smaller_bank_still_moves_to_its_position() {
        let ten_kit_909 = 1.5 / 10.0;
        let mut params = drum_rack::PARAM_DEFAULTS.to_vec();
        params[drum_rack::P_KIT] = ten_kit_909;
        let stored = [crate::session::SessionSelector { param: drum_rack::P_KIT, index: 1 }];
        crate::session::apply_selectors(InstrumentType::DrumRack, &mut params, &stored);
        assert_eq!(drum_rack::discrete_label(drum_rack::P_KIT, params[drum_rack::P_KIT]), Some("909"));
    }

    /// Every number a panel holds is written as the shortest text that reads
    /// back as the same `f32`, and that text writes back unchanged — so a
    /// default spelled short in the source (`0.166667`) is saved and reread
    /// as `0.166667`, never widened to `0.16666667`.
    #[test]
    fn every_panel_value_round_trips_through_its_text() {
        for (instrument, panel) in every_panel() {
            for value in panel {
                let text = serde_json::to_string(&value).unwrap();
                let read: f32 = serde_json::from_str(&text).unwrap();
                assert_eq!(read.to_bits(), value.to_bits(), "{instrument:?}: {value} read back as {read}");
                assert_eq!(serde_json::to_string(&read).unwrap(), text, "{instrument:?}: {text} rewritten");
            }
        }
        let read: f32 = serde_json::from_str("0.166667").unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), "0.166667");
    }

    /// Nothing in the walk can be made to hang or to index off the end by a
    /// knob that arrived as nonsense — `synth_params` is public and a session
    /// file is a text file someone can edit.
    #[test]
    fn nonsense_knob_values_land_on_a_real_position() {
        for value in [-1.0f32, 0.0, 1.0, 2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let index = index_of(InstrumentType::DrumRack, drum_rack::P_KIT, value).unwrap();
            assert!(index < drum_rack::KIT_COUNT, "{value} landed on position {index}");
        }
    }

    /// A notched control steps notch to notch, landing on exactly `n /
    /// count`; part way it goes to the next notch in the direction it is
    /// pushed; it stops at both ends; and it is not a selector, so nothing
    /// saves it by position.
    #[test]
    fn a_drawbar_steps_notch_to_notch_and_saves_as_it_is() {
        use phosphor_dsp::organ;
        let bar = organ::P_UPPER_B;
        let count = notches(InstrumentType::B3, bar).unwrap();
        assert_eq!(count, 8);
        let mut value = 0.0;
        for n in 1..=8 {
            value = step_notches(value, count, 1);
            assert_eq!(value.to_bits(), (n as f32 / 8.0).to_bits());
        }
        assert_eq!(step_notches(value, count, 1), 1.0);
        assert_eq!(step_notches(3.4 / 8.0, count, 1), 4.0 / 8.0);
        assert_eq!(step_notches(3.4 / 8.0, count, -1), 3.0 / 8.0);
        assert_eq!(step_notches(0.0, count, -1), 0.0);
        assert_eq!(step_notches(0.25, count, 5), 7.0 / 8.0);
        let split = notches(InstrumentType::B3, organ::P_SPLIT).unwrap();
        assert_eq!(step_notches(60.0 / 127.0, split, 1).to_bits(), (61.0f32 / 127.0).to_bits());
        assert!(!is_discrete(InstrumentType::B3, bar));
        assert_eq!(notches(InstrumentType::Rhodes, 1), None);
    }
}
