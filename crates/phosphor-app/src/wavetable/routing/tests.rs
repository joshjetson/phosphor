use phosphor_dsp::wavetable::bank::patch;
use phosphor_dsp::wavetable::matrix::{Plan, Spread, SOURCE_COUNT};
use phosphor_dsp::wavetable::panel::{filt, filter_param, osc, osc_param, OSCS, PARAM_COUNT};

use super::*;

/// Init, its matrix emptied, with each routing written into its slot.
fn panel(placed: &[(usize, Routing)]) -> [f32; PARAM_COUNT] {
    let mut params: [f32; PARAM_COUNT] = crate::wavetable::testing::unrouted().try_into().unwrap();
    for (slot, routing) in placed {
        for (index, value) in writes(*slot, routing) {
            params[index] = value;
        }
    }
    params
}

fn cutoff() -> usize {
    filter_param(0, filt::CUTOFF)
}

/// A routing written is the routing read back, and the one the voice's
/// own plan plays: its source moves its knob by its amount, through its via.
#[test]
fn a_routing_written_is_the_one_played() {
    // Amounts a knob holds exactly, so the read-back is the very routing.
    let r = Routing { amount: -0.5, via: Source::Wheel, via_amount: 0.5, ..fresh(Source::Lfo2, cutoff()) };
    let params = panel(&[(3, r)]);
    assert_eq!(routings(&params).collect::<Vec<_>>(), vec![Placed { slot: 3, routing: r }], "Init has routings of its own");
    let mut sources = [0.0f32; SOURCE_COUNT];
    sources[Source::Lfo2 as usize] = 1.0;
    sources[Source::Wheel as usize] = 1.0;
    let mut offsets = [0.0f32; PARAM_COUNT];
    Plan::read(&params).apply(&sources, &mut offsets, &mut [Spread::default(); OSCS]);
    assert!((offsets[cutoff()] + 0.5).abs() < 1e-6, "the plan moved the cutoff by {}", offsets[cutoff()]);
}

/// A fresh routing starts a quarter of the way, the way its source moves
/// by nature.
#[test]
fn a_fresh_routing_starts_at_its_source_polarity() {
    for &source in sources() {
        let r = fresh(source, cutoff());
        assert_eq!(r.amount, START_AMOUNT);
        let bipolar = matches!(
            source,
            Source::Lfo1 | Source::Lfo2 | Source::Lfo3 | Source::Lfo4 | Source::Note | Source::Bend | Source::Random | Source::Spread
        );
        assert_eq!(r.bipolar, bipolar, "{source:?}");
    }
    assert_eq!(CHIPS.map(chip_label), ["E2", "E3", "L1", "L2", "L3", "L4", "M1", "M2", "M3", "M4"]);
}

/// Clearing a slot leaves it as Init has it and frees it for the next; a
/// matrix of thirty-two has none free.
#[test]
fn a_cleared_slot_is_free_again() {
    let params = panel(&[(0, fresh(Source::Env2, cutoff())), (1, fresh(Source::Lfo1, cutoff()))]);
    assert_eq!(free_slot(&params), Some(2));
    let mut cleared = params;
    for (index, value) in clearing(0) {
        cleared[index] = value;
    }
    assert_eq!(free_slot(&cleared), Some(0));
    // As Init leaves a slot it does not use: its last.
    let init = patch(0);
    let last = SLOTS - 1;
    assert!((0..slot::COUNT).all(|f| clearing(0)[f].1 == init[slot_param(last, f)]));
    let full = panel(&(0..SLOTS).map(|s| (s, fresh(Source::Random, cutoff()))).collect::<Vec<_>>());
    assert_eq!(free_slot(&full), None);
}

/// A knob's range is its setting moved by every live routing's reach: one
/// way for a unipolar slot, both for a bipolar one, nothing for a muted
/// one, and never past its travel.
#[test]
fn the_range_adds_every_live_routing() {
    let up = fresh(Source::Env2, cutoff());
    let wide = Routing { amount: 0.1, ..fresh(Source::Lfo1, cutoff()) };
    let muted = Routing { on: false, ..fresh(Source::Macro1, cutoff()) };
    let params = panel(&[(0, up), (1, wide), (2, muted)]);
    let (low, high) = onto(&params, cutoff()).range(0.5).unwrap();
    assert!((low - 0.4).abs() < 1e-6 && (high - 0.85).abs() < 1e-6, "{low}..{high}");
    assert_eq!(onto(&params, cutoff()).range(0.9).unwrap().1, 1.0);
    assert_eq!(onto(&params, osc_param(0, osc::POS)).range(0.5), None);
    assert_eq!(onto(&panel(&[(2, muted)]), cutoff()).range(0.5), None, "a muted routing drew a range");
    // The one pass over every knob finds what the knob by knob does.
    let each = onto_each(&params);
    assert_eq!(each.len(), params.len());
    assert!((0..params.len()).all(|i| each[i] == onto(&params, i)));
}

/// The name's mark: one routing `◆`, two `◆2`, all muted hollow.
#[test]
fn the_mark_counts_and_shows_muting() {
    let one = fresh(Source::Env2, cutoff());
    let two = fresh(Source::Lfo1, cutoff());
    let off = Routing { on: false, ..one };
    let mark = |placed: &[(usize, Routing)]| onto(&panel(placed), cutoff()).mark();
    assert_eq!(mark(&[]), "");
    assert_eq!(mark(&[(0, one)]), "\u{25c6}");
    assert_eq!(mark(&[(0, one), (1, two)]), "\u{25c6}2");
    assert_eq!(mark(&[(0, off)]), "\u{25c7}");
    assert_eq!(mark(&[(0, off), (1, Routing { on: false, ..two })]), "\u{25c7}2");
    assert_eq!(mark(&[(0, off), (1, two)]), "\u{25c6}2");
}

/// The words: the status line lists a knob's routings, a row reads source
/// to knob, unison is refused anywhere but a position, and a second pick
/// of a source finds the routing it already has.
#[test]
fn the_words_name_what_routes_where() {
    let a = Routing { amount: 0.75, ..fresh(Source::Lfo1, cutoff()) };
    let b = Routing { amount: -0.25, on: false, ..fresh(Source::Env2, cutoff()) };
    let params = panel(&[(0, a), (1, b)]);
    assert_eq!(summary(&params, cutoff()), "f1 cut \u{00b7} lfo 1 +75% \u{00b7} env 2 -25% (off)");
    assert_eq!(row_text(&a), "lfo 1 \u{2192} f1 cut \u{00b7} +75% \u{00b7} bi");
    let via = Routing { via: Source::Wheel, via_amount: 0.5, ..a };
    assert_eq!(row_text(&via), "lfo 1 \u{2192} f1 cut \u{00b7} +75% \u{00b7} bi \u{00b7} via mod whl 50%");
    assert_eq!(summary(&params, osc_param(0, osc::POS)), "");
    assert!(refusal(Source::Spread, cutoff()).is_some());
    assert_eq!(refusal(Source::Spread, osc_param(1, osc::POS)), None);
    assert_eq!(refusal(Source::Lfo1, cutoff()), None);
    assert_eq!(existing(&params, Source::Env2, cutoff()), Some(Placed { slot: 1, routing: b }));
    assert_eq!(existing(&params, Source::Env3, cutoff()), None);
}
