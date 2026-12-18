//! Euclidean rhythms, from the keys: the hits and rot knobs on the lane
//! panel, `<`/`>` on the grid, and what `u` makes of a sweep.
//!
//! The spacing itself is pinned in `phosphor_app::sequencer::euclid`; these
//! prove the keys reach it, say what they did, and undo as one thought.

use crossterm::event::KeyCode;

use phosphor_app::sequencer::ops::SeqOp;
use phosphor_app::sequencer::SequencerState;
use phosphor_app::state::{InstrumentType, Pane, SeqBand, SeqKnob};
use phosphor_core::pattern::Lane;

use crate::app::App;
use crate::test_support::{press, press_ctrl, press_shift, screen};

fn grid_app() -> App {
    let mut app = App::new(
        phosphor_core::EngineConfig { buffer_size: 512, sample_rate: 44_100 },
        false,
        false,
    );
    app.create_instrument_track(InstrumentType::Sequencer);
    app.nav.focus_pane(Pane::ClipView);
    let _ = app.drain_mixer_commands();
    app
}

fn state(app: &App) -> &SequencerState {
    app.nav.current_track().unwrap().sequencer.as_deref().unwrap()
}

fn lane(app: &App) -> Lane {
    let s = state(app);
    s.pattern().lanes[s.lane_cursor()]
}

/// The lane as the papers print it, over the pattern's length.
fn drawn(app: &App) -> String {
    let steps = state(app).pattern().step_count();
    lane(app).steps[..steps].iter().map(|s| if s.on { 'x' } else { '.' }).collect()
}

fn flash(app: &App) -> String {
    app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
}

/// Stand on a knob of the lane panel and hold it.
fn hold(app: &mut App, knob: SeqKnob) {
    let at = crate::app::sequencer_keys::step_knobs(state(app))
        .iter()
        .position(|&k| k == knob)
        .expect("the lane panel has the knob");
    app.nav.clip_view.sequencer.focus_band(SeqBand::Step);
    app.nav.clip_view.sequencer.knob = at;
    press(app, KeyCode::Enter);
    assert!(app.nav.clip_view.sequencer.locked);
}

#[test]
fn a_held_hits_sweep_spreads_the_kick_and_undoes_in_one_press() {
    let mut app = grid_app();
    hold(&mut app, SeqKnob::Hits);
    for _ in 0..5 {
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(drawn(&app), "x..x..x..x..x...", "E(5,16)");
    assert_eq!(flash(&app), "BD \u{00b7} 5 hits over 16 \u{00b7} u undoes");

    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(drawn(&app), "................", "one u takes back the whole sweep");
    assert_eq!(flash(&app), "undo: hits");
    press_ctrl(&mut app, 'r');
    assert_eq!(drawn(&app), "x..x..x..x..x...");
}

#[test]
fn shift_strides_a_beat_and_a_full_lane_says_so() {
    let mut app = grid_app();
    hold(&mut app, SeqKnob::Hits);
    press_shift(&mut app, 'L');
    assert_eq!(drawn(&app), "x...x...x...x...", "four on the floor");
    for _ in 0..3 {
        press_shift(&mut app, 'L');
    }
    assert_eq!(drawn(&app), "xxxxxxxxxxxxxxxx");
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(flash(&app), "16 hits is every step");
    for _ in 0..4 {
        press_shift(&mut app, 'H');
    }
    assert_eq!(drawn(&app), "................");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(flash(&app), "BD has no hits \u{00b7} l adds one");
}

#[test]
fn the_rot_knob_turns_the_row_and_undoes_in_one_press() {
    let mut app = grid_app();
    // Written by hand, so the setup is a step of its own on the undo stack
    // rather than the front of the sweep (sequencer sweeps fold together).
    for step in [0, 5, 10] {
        app.sequencer_op(SeqOp::SelectStep(step));
        app.sequencer_op(SeqOp::ToggleStep);
    }
    let before = drawn(&app);
    assert_eq!(before, "x....x....x.....");
    hold(&mut app, SeqKnob::Rot);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(drawn(&app), "..x....x....x...");
    press(&mut app, KeyCode::Char('h'));
    assert_eq!(drawn(&app), ".x....x....x....");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(drawn(&app), before);
}

/// Trig shift works on whichever row the cursor is on, a synth's included,
/// and carries each step whole.
#[test]
fn angle_brackets_turn_any_row_on_the_grid() {
    for child in [InstrumentType::DrumRack, InstrumentType::Juno60] {
        let mut app = grid_app();
        app.sequencer_op(SeqOp::SetChild(child));
        app.sequencer_op(SeqOp::SelectLane(3));
        app.sequencer_op(SeqOp::ToggleStep);
        app.sequencer_op(SeqOp::ToggleAccent);
        let first = lane(&app).steps[0];
        let kit = app.nav.current_track().and_then(|t| t.drum_kit());
        let name = crate::ui::lane_label(state(&app), kit, 3);

        press(&mut app, KeyCode::Char('>'));
        assert_eq!(lane(&app).steps[1], first, "{child:?}: the step moved whole");
        assert!(!lane(&app).steps[0].on);
        assert_eq!(flash(&app), format!("{name} rotated \u{00b7} step 1 is now step 2"));

        press(&mut app, KeyCode::Char('<'));
        press(&mut app, KeyCode::Char('<'));
        assert_eq!(lane(&app).steps[15], first, "{child:?}: wrapped to the last step");
        assert_eq!(flash(&app), format!("{name} rotated \u{00b7} step 1 is now step 16"));
        assert_eq!(state(&app).lane_cursor(), 3, "the cursor stayed on its row");
    }
}

#[test]
fn turning_an_empty_row_says_how_to_fill_it() {
    let mut app = grid_app();
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(flash(&app), "nothing on BD to turn \u{00b7} n writes a step");
}

/// Both knobs read at the smallest supported size: the panel scrolls to the
/// row the cursor is on, as it does for every other knob.
#[test]
fn the_knobs_show_on_the_smallest_screen() {
    for child in [InstrumentType::DrumRack, InstrumentType::Juno60] {
        let mut app = grid_app();
        app.sequencer_op(SeqOp::SetChild(child));
        app.sequencer_op(SeqOp::Euclid { hits: 5 });
        hold(&mut app, SeqKnob::Hits);
        let text = screen(&app, 60, 16);
        assert!(text.contains("hits") && text.contains("5/16"), "{child:?} at 60x16:\n{text}");
        press(&mut app, KeyCode::Esc);
        hold(&mut app, SeqKnob::Rot);
        let text = screen(&app, 60, 16);
        assert!(text.contains("\u{25c2} \u{25b8}"), "{child:?} at 60x16:\n{text}");
    }
}

/// Spreading the hits and then turning the row are two decisions, so they
/// are two presses of `u` even when made in one breath.
#[test]
fn hits_then_rot_are_two_undo_steps() {
    let mut app = grid_app();
    hold(&mut app, SeqKnob::Hits);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Esc);
    hold(&mut app, SeqKnob::Rot);
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(drawn(&app), ".x.......x......");

    press(&mut app, KeyCode::Char('u'));
    assert_eq!(drawn(&app), "x.......x.......", "the first u takes back the turn only");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(drawn(&app), "................");
}

/// The same turn on two rows is two changes, one per row.
#[test]
fn a_turn_on_two_rows_is_two_undo_steps() {
    let mut app = grid_app();
    for lane in [0, 1] {
        app.sequencer_op(SeqOp::SelectLane(lane));
        app.sequencer_op(SeqOp::SelectStep(0));
        app.sequencer_op(SeqOp::ToggleStep);
    }
    app.sequencer_op(SeqOp::SelectLane(0));
    press(&mut app, KeyCode::Char('>'));
    app.sequencer_op(SeqOp::SelectLane(1));
    press(&mut app, KeyCode::Char('>'));
    let on = |app: &App, lane: usize, step: usize| state(app).pattern().lanes[lane].steps[step].on;
    assert!(on(&app, 0, 1) && on(&app, 1, 1));

    press(&mut app, KeyCode::Char('u'));
    assert!(on(&app, 0, 1) && on(&app, 1, 0), "the first u takes back the second row only");
    press(&mut app, KeyCode::Char('u'));
    assert!(on(&app, 0, 0) && on(&app, 1, 0));
}

#[test]
fn a_full_row_of_the_same_step_has_nothing_to_turn() {
    let mut app = grid_app();
    app.sequencer_op(SeqOp::Euclid { hits: 16 });
    let before = lane(&app);
    let newest = app.nav.undo_stack.newest_id();
    press(&mut app, KeyCode::Char('>'));
    assert_eq!(lane(&app), before);
    assert_eq!(app.nav.undo_stack.newest_id(), newest, "a refusal landed on undo");
    assert_eq!(flash(&app), "every step of BD is the same \u{00b7} nothing to turn");
}

/// A full row of different notes turns: the order of the notes is the change.
#[test]
fn a_full_row_of_different_steps_turns() {
    let mut app = grid_app();
    app.sequencer_op(SeqOp::Euclid { hits: 16 });
    app.sequencer_op(SeqOp::SelectStep(0));
    app.sequencer_op(SeqOp::ToggleAccent);
    press(&mut app, KeyCode::Char('>'));
    assert!(lane(&app).steps[1].accent && !lane(&app).steps[0].accent);
    assert_eq!(flash(&app), "BD rotated \u{00b7} step 1 is now step 2");
}

/// A frozen track asks before its music changes, and asking changes
/// nothing: not the row, not the undo stack.
#[test]
fn a_frozen_track_asks_before_a_turn() {
    use phosphor_app::freeze::Frozen;
    let mut app = grid_app();
    app.sequencer_op(SeqOp::Euclid { hits: 3 });
    let ti = app.nav.track_cursor;
    app.nav.tracks[ti].frozen = Some(Frozen::new(
        std::path::PathBuf::from("song.samples/freeze/seq.wav"),
        None,
        std::sync::Arc::clone(&app.nav.tempo),
        None,
    ));
    let before = lane(&app);
    let newest = app.nav.undo_stack.newest_id();

    press(&mut app, KeyCode::Char('>'));
    assert!(app.nav.confirm_modal.open, "no unfreeze question");
    assert_eq!(lane(&app), before);
    assert_eq!(app.nav.undo_stack.newest_id(), newest, "the question landed on undo");
}
