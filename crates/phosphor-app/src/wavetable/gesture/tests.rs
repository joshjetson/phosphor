//! The modulation gestures and the routings list, on a wavetable track's
//! panel: what each makes of the slots, and its undo steps.

use phosphor_core::project::TrackKind;
use phosphor_dsp::wavetable::bank::patch;
use phosphor_dsp::wavetable::panel::{filt, filter_param, osc, osc_param, P_FILTER_MODE, SLOTS};

use super::*;
use crate::state::{ClipTab, ClipViewFocus, Pane, TrackState};
use crate::wavetable::routing::{routings, Placed};
use crate::wavetable::routings_list::{Field, Filter};

/// A wavetable track at Init, its panel open, the cursor on `knob`.
fn nav_on(knob: usize) -> NavState {
    let mut nav = NavState::new(crate::state::initial_tracks());
    let mut track = TrackState::new("wt", 0, true, TrackKind::Instrument, vec![]);
    track.instrument_type = Some(InstrumentType::Wavetable);
    track.synth_params = patch(0).to_vec();
    nav.tracks.insert(0, track);
    nav.track_cursor = 0;
    nav.focused_pane = Pane::ClipView;
    nav.clip_view.clip_tab = ClipTab::InstConfig;
    nav.clip_view.focus = ClipViewFocus::PianoRoll;
    nav.clip_view.synth_param_cursor = knob;
    nav
}

fn cutoff() -> usize {
    filter_param(0, filt::CUTOFF)
}

fn all(nav: &NavState) -> Vec<Placed> {
    routings(nav.wavetable_panel().unwrap()).collect()
}

fn steps(nav: &NavState) -> usize {
    nav.undo_stack.done().len()
}

/// Destination first: `a`, a source, a depth, Enter — one routing at the
/// depth chosen, one undo step, and the source list opens on it next time.
#[test]
fn a_source_picked_for_a_knob_is_routed_at_the_depth_held() {
    let mut nav = nav_on(cutoff());
    nav.open_mod_sources();
    let Mode::Choosing { cursor, .. } = nav.wavetable_mod.mode else { panic!("no list") };
    assert_eq!(routing::sources()[cursor], Source::Lfo1, "the list opened elsewhere");
    nav.move_mod_source(-2);
    let step = nav.choose_mod_source();
    assert!(!step.changed.is_empty(), "a new routing changed nothing");
    assert_eq!(steps(&nav), 0, "an undo step before the gesture ended");
    for _ in 0..3 {
        nav.turn_mod_depth(0.1);
    }
    nav.turn_mod_depth(-0.01);
    nav.keep_mod_depth();
    let made = all(&nav);
    assert_eq!(made.len(), 1);
    let r = made[0].routing;
    assert_eq!((r.source, r.dest), (routing::sources()[cursor - 2], cutoff()));
    assert!((r.amount - 0.54).abs() < 1e-3, "depth {}", r.amount);
    assert_eq!(steps(&nav), 1, "the gesture took {} undo steps", steps(&nav));
    assert!(matches!(nav.wavetable_mod.mode, Mode::Off));
    nav.open_mod_sources();
    let Mode::Choosing { cursor: again, .. } = nav.wavetable_mod.mode else { panic!() };
    assert_eq!(again, cursor - 2, "the list forgot the source picked last");
}

/// Esc while holding puts the slot back: nothing made, nothing to undo;
/// on a routing the knob already had, its old depth.
#[test]
fn esc_puts_the_slot_back() {
    let mut nav = nav_on(cutoff());
    nav.open_mod_sources();
    nav.choose_mod_source();
    nav.cancel_mod();
    assert!(all(&nav).is_empty(), "a cancelled routing was kept");
    assert_eq!(steps(&nav), 0);
    nav.open_mod_sources();
    nav.choose_mod_source();
    nav.keep_mod_depth();
    let kept = all(&nav)[0].routing;
    // The same source again holds the routing it has rather than adding one.
    nav.open_mod_sources();
    nav.choose_mod_source();
    nav.turn_mod_depth(0.5);
    nav.cancel_mod();
    assert_eq!(all(&nav), vec![Placed { slot: 0, routing: kept }]);
}

/// A new routing brought to nothing and kept is not made; unison is
/// refused off a position; a full matrix says so; a switch is not offered.
#[test]
fn the_gesture_refuses_what_would_do_nothing() {
    let mut nav = nav_on(cutoff());
    nav.open_mod_sources();
    nav.choose_mod_source();
    nav.turn_mod_depth(-routing::START_AMOUNT);
    let step = nav.keep_mod_depth();
    assert!(all(&nav).is_empty(), "a routing at nothing was made");
    assert!(step.say.unwrap().contains("nothing routed"));
    let step = nav.route(Source::Spread, cutoff());
    assert!(step.say.unwrap().contains("position"));
    assert!(all(&nav).is_empty());
    nav.clip_view.synth_param_cursor = osc_param(0, osc::POS);
    nav.route(Source::Spread, osc_param(0, osc::POS));
    nav.keep_mod_depth();
    assert_eq!(all(&nav).len(), 1, "unison was refused on a position");
    for slot in 1..SLOTS {
        nav.write_slot(slot, &routing::fresh(Source::Random, cutoff()));
    }
    assert_eq!(nav.route(Source::Env3, cutoff()).say.as_deref(), Some(routing::FULL));
    assert!(matches!(nav.wavetable_mod.mode, Mode::Off));
    nav.clip_view.synth_param_cursor = P_FILTER_MODE;
    assert!(nav.open_mod_sources().say.is_some(), "a switch offered sources");
    assert!(matches!(nav.wavetable_mod.mode, Mode::Off));
}

/// Source first: a chip picked up and carried to a knob routes there.
#[test]
fn a_chip_carried_to_a_knob_routes_onto_it() {
    let mut nav = nav_on(0);
    nav.wavetable_mod.chip = Some(3);
    nav.pick_up_chip();
    assert!(matches!(nav.wavetable_mod.mode, Mode::Carrying(Source::Lfo2)));
    assert_eq!(nav.wavetable_mod.chip, None, "the cursor stayed on the strip");
    nav.clip_view.synth_param_cursor = cutoff();
    nav.drop_carried();
    nav.keep_mod_depth();
    let r = all(&nav)[0].routing;
    assert_eq!((r.source, r.dest, r.amount, r.bipolar), (Source::Lfo2, cutoff(), routing::START_AMOUNT, true));
}

/// The routings list: filtered, held, turned, muted, removed after asking,
/// copied and pasted as a new routing — every change an undo step.
#[test]
fn the_routings_list_edits_every_field() {
    let mut nav = nav_on(cutoff());
    nav.route(Source::Env2, cutoff());
    nav.keep_mod_depth();
    nav.route(Source::Lfo1, osc_param(0, osc::POS));
    nav.keep_mod_depth();
    let before = steps(&nav);
    nav.open_routings(Filter::Knob(cutoff()), None);
    assert_eq!(nav.routing_rows().len(), 1);
    nav.open_routings(Filter::All, Some(1));
    assert_eq!(nav.routing_here().unwrap().slot, 1, "the cursor missed the slot it opened on");
    nav.hold_routing();
    for _ in 0..5 {
        nav.turn_routing(true, false);
    }
    assert!((nav.routing_here().unwrap().routing.amount - 0.30).abs() < 1e-3);
    assert_eq!(steps(&nav), before + 1, "a sweep of one field took more than one step");
    nav.move_routing_cursor(1);
    assert_eq!(nav.routings_list().unwrap().field, Some(Field::Source));
    nav.move_routing_cursor(2);
    nav.turn_routing(true, false);
    assert_eq!(nav.routing_here().unwrap().routing.via, routing::sources()[0], "the via stepped off off wrongly");
    nav.turn_routing(false, false);
    assert_eq!(nav.routing_here().unwrap().routing.via, Source::Off);
    nav.back_out_of_routings();
    nav.mute_routing();
    assert!(!nav.routing_here().unwrap().routing.on);
    nav.copy_routing();
    nav.paste_routing();
    assert_eq!(all(&nav).len(), 3, "paste did not add a routing");
    assert_eq!(nav.routing_here().unwrap().slot, 2, "the cursor is not on the pasted routing");
    nav.ask_remove_routing();
    assert!(nav.asking_to_remove_routing());
    nav.answer_remove_routing(false);
    assert_eq!(all(&nav).len(), 3, "a no removed it");
    nav.ask_remove_routing();
    nav.answer_remove_routing(true);
    assert_eq!(all(&nav).len(), 2);
    nav.back_out_of_routings();
    assert!(matches!(nav.wavetable_mod.mode, Mode::Off), "esc did not close the list");
}
