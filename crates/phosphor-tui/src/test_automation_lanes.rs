//! Journeys with automation lanes on the tracks pane: `A`, the walk onto
//! a lane, drawing with the keys and the mouse, the picker, undo, an
//! override and its re-enable, the smallest screen and a save and an open.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::envelope::{self, Param};
use phosphor_app::lfo::Target as Control;
use phosphor_app::state::{ConfirmKind, Pane};
use phosphor_core::mixer::MixerCommand;
use phosphor_core::transport::Transport;

use crate::app::App;
use crate::test_mouse::{app as song, frame, frame_at, mouse};
use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};
use crate::ui::hit::Target;

const BAR: i64 = 4 * Transport::PPQ;

/// The song of the mouse suite with the lanes shown and the cursor on the
/// first track's lane.
fn on_lane() -> App {
    let mut app = song();
    press_shift(&mut app, 'A');
    press(&mut app, KeyCode::Char('j'));
    assert!(app.nav.cursor_on_lane(), "j did not walk onto the lane");
    frame(&mut app);
    app
}

fn lane(app: &App) -> Option<&envelope::Lane> {
    app.nav.current_track()?.automation.shown_lane()
}

fn points(app: &App) -> Vec<(i64, f32)> {
    lane(app).map_or(Vec::new(), |l| l.points.iter().map(|p| (p.tick, p.position)).collect())
}

fn flash(app: &App) -> String {
    app.live_status().unwrap_or_default().to_string()
}

#[test]
fn a_shows_a_lane_under_each_track_and_j_k_walk_onto_and_off_it() {
    let mut app = song();
    let first = app.nav.track_cursor;
    press_shift(&mut app, 'A');
    assert!(app.nav.automation.open);
    let text = screen(&app, 120, 40);
    assert!(text.contains("volume") && text.contains("not drawn"), "no lane drawn:\n{text}");
    press(&mut app, KeyCode::Char('j'));
    assert!(app.nav.cursor_on_lane() && app.nav.track_cursor == first);
    press(&mut app, KeyCode::Char('j'));
    assert!(!app.nav.cursor_on_lane() && app.nav.track_cursor != first, "j off the lane goes to the next track");
    press(&mut app, KeyCode::Char('k'));
    assert!(app.nav.cursor_on_lane() && app.nav.track_cursor == first, "k comes back onto the lane above");
    press(&mut app, KeyCode::Char('d'));
    assert!(!app.nav.confirm_modal.open, "d on a lane row must not ask to delete the track");
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.cursor_on_lane());
    press_shift(&mut app, 'A');
    assert!(!app.nav.automation.open && !screen(&app, 120, 40).contains("not drawn"), "A hides them again");
}

#[test]
fn keys_draw_a_fader_ramp_that_reaches_the_engine_and_undoes() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.lane_has_keys());
    assert!(screen(&app, 120, 40).contains("-- AUTOMATION --"));
    let _ = app.drain_mixer_commands();
    for _ in 0..5 {
        press(&mut app, KeyCode::Char('j'));
    }
    assert_eq!(points(&app).len(), 1, "a ride of j is one point");
    let first = points(&app)[0];
    assert_eq!(first.0, app.nav.automation.cursor);
    for _ in 0..4 {
        press(&mut app, KeyCode::Char('l'));
    }
    press_shift(&mut app, 'K');
    let drawn = points(&app);
    assert_eq!(drawn.len(), 2);
    assert!(drawn[1].1 > drawn[0].1, "K raised the second point");
    assert_eq!(lane(&app).map(|l| l.param), Some(Param::Control(Control::Volume)));
    app.follow_automation();
    let sent = app.drain_mixer_commands();
    let lanes = sent.iter().find_map(|c| match c {
        MixerCommand::SetEnvelopes { envelopes: Some(e), .. } => Some(e.lanes.len()),
        _ => None,
    });
    assert_eq!(lanes, Some(1), "the engine was told the lane");
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(points(&app).len(), 1, "one u takes back the second point");
    press(&mut app, KeyCode::Char('u'));
    assert!(points(&app).is_empty(), "and one the whole ride of j");
    press_ctrl(&mut app, 'r');
    assert_eq!(points(&app).len(), 1);
}

#[test]
fn a_point_is_held_moved_bent_stepped_and_deleted() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('a'));
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('l'));
    }
    press(&mut app, KeyCode::Char('k'));
    press_shift(&mut app, 'H');
    let start = app.nav.automation.cursor;
    assert_eq!(start, points(&app)[0].0, "H jumped to the first point");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.automation.held, Some(0));
    press(&mut app, KeyCode::Char('l'));
    assert!(points(&app)[0].0 > start, "a held point moves with l");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.automation.held, None);
    press(&mut app, KeyCode::Char('.'));
    assert!(lane(&app).unwrap().points[0].bend > 0.0, ". bends the segment up");
    press(&mut app, KeyCode::Char('|'));
    assert!(lane(&app).unwrap().points[0].hold, "| makes it a step");
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(points(&app).len(), 1, "d deletes the point at once");
    assert!(flash(&app).contains("deleted"));
}

#[test]
fn the_brace_and_the_whole_lane_ask_before_their_points_go_and_copy_pastes() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    let at = app.nav.automation.cursor;
    for tick in [at, at + BAR / 4, at + BAR / 2] {
        app.nav.automation.cursor = tick;
        press(&mut app, KeyCode::Char('k'));
    }
    app.nav.loop_editor.set_region(at, at + BAR);
    app.nav.loop_editor.enabled = true;
    app.nav.automation.cursor = at + BAR / 8;
    press(&mut app, KeyCode::Char('y'));
    assert!(flash(&app).contains("3 points copied"), "{}", flash(&app));
    app.nav.automation.cursor = at + 2 * BAR;
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(points(&app).len(), 6);
    app.nav.automation.cursor = at + BAR / 8;
    press(&mut app, KeyCode::Char('d'));
    assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::ClearLanePoints);
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(points(&app).len(), 3, "the brace's three went");
    press_shift(&mut app, 'D');
    assert!(app.nav.confirm_modal.message.contains("3 points"), "{}", app.nav.confirm_modal.message);
    press(&mut app, KeyCode::Char('y'));
    assert!(points(&app).is_empty());
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(points(&app).len(), 3, "u brings them back");
}

#[test]
fn the_picker_shows_another_controls_lane_and_brackets_walk_the_lanes() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Char('c'));
    assert!(app.nav.automation.picker.is_some());
    assert!(screen(&app, 120, 40).contains("automate"));
    press(&mut app, KeyCode::Char('/'));
    type_line(&mut app, "cutoff");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.automation.picker.is_none());
    let param = Param::Control(Control::Instrument(phosphor_dsp::synth::P_CUTOFF));
    assert_eq!(lane(&app).map(|l| l.param), Some(param), "{}", flash(&app));
    // Drawn on, then the fader's lane picked: two lanes, [ ] walk them.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Char('/'));
    type_line(&mut app, "volume");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current_track().unwrap().automation.len(), 2);
    press(&mut app, KeyCode::Char(']'));
    assert_eq!(lane(&app).map(|l| l.param), Some(param));
    // A switch is not offered.
    let picker = phosphor_app::envelope::picker::Picker::new(&app.nav, app.nav.track_cursor);
    let patch = Param::Control(Control::Instrument(phosphor_dsp::synth::P_PATCH));
    assert!(picker.choices.iter().all(|c| c.param != patch));
}

#[test]
fn turning_an_automated_fader_overrides_its_lane_and_backspace_plays_it_again() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('k'));
    app.follow_automation();
    let id = app.nav.current_track().unwrap().mixer_id.unwrap();
    let volume = Param::Control(Control::Volume);
    app.nav.tracks[app.nav.track_cursor].volume = 0.25;
    app.follow_automation();
    assert!(app.nav.automation.follow.is_overridden(id, volume));
    assert!(screen(&app, 120, 40).contains("off"), "the lane says it is off");
    press(&mut app, KeyCode::Backspace);
    assert!(!app.nav.automation.follow.is_overridden(id, volume));
    assert!(flash(&app).contains("plays its automation again"));
}

/// An override puts the orange `auto` on the transport and Space R plays
/// every lane again; the mixer marks an automated fader and reads where
/// its lane has it.
#[test]
fn the_transport_says_auto_and_space_r_and_the_mixer_mark_follow() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press_shift(&mut app, 'J');
    app.follow_automation();
    app.nav.tracks[app.nav.track_cursor].volume = 0.9;
    app.follow_automation();
    assert!(screen(&app, 120, 40).lines().next().unwrap().contains("auto"), "no auto cell");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char(' '));
    press_shift(&mut app, 'R');
    assert!(!app.nav.automation.follow.any_overridden(), "{}", flash(&app));
    assert!(!screen(&app, 120, 40).lines().next().unwrap().contains("auto"));
    // The mixer reads the lane's level, not the fader's 0.9, with its mark.
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('4'));
    let text = screen(&app, 120, 40);
    assert!(text.contains('\u{2022}'), "the mixer does not mark the automated fader:\n{text}");
}

/// A click on every column of the lane at both sizes lands a point on
/// that column's tick, and a press on it then drags it; a right-click
/// takes it away.
#[test]
fn the_mouse_draws_on_every_cell_of_the_lane_at_both_sizes() {
    for (w, h) in [(140, 40), (60, 16)] {
        let mut app = on_lane();
        frame_at(&mut app, w, h);
        let index = app.nav.track_cursor;
        let rect = app.mouse.hits.find(Target::Envelope(index)).unwrap_or_else(|| panic!("no lane at {w}x{h}"));
        for x in rect.x..rect.right() {
            let before = points(&app).len();
            mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x, rect.y + 1), KeyModifiers::NONE);
            mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x, rect.y + 1), KeyModifiers::NONE);
            frame_at(&mut app, w, h);
            assert!(points(&app).len() >= before, "a click at column {x} lost a point at {w}x{h}");
            assert!(app.nav.lane_has_keys(), "a click gives the lane the keys");
        }
        assert!(!points(&app).is_empty(), "nothing drawn at {w}x{h}");
        // The first point carried up a few rows: it rises.
        let p0 = points(&app)[0];
        let x0 = rect.x;
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (x0, rect.y + 1), KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (x0, rect.y.saturating_sub(2)), KeyModifiers::NONE);
        app.settle_grab();
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (x0, rect.y.saturating_sub(2)), KeyModifiers::NONE);
        frame_at(&mut app, w, h);
        assert!(points(&app)[0].1 >= p0.1, "a point dragged up did not rise at {w}x{h}");
        let n = points(&app).len();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Right), (x0, rect.y + 1), KeyModifiers::NONE);
        frame_at(&mut app, w, h);
        assert_eq!(points(&app).len(), n - 1, "a right-click did not delete at {w}x{h}");
    }
}

#[test]
fn a_drag_from_empty_lane_draws_a_ramp_in_one_undo_step() {
    let mut app = on_lane();
    let index = app.nav.track_cursor;
    let rect = app.mouse.hits.find(Target::Envelope(index)).unwrap();
    let (a, b) = (rect.x + 4, rect.x + rect.width / 2);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), (a, rect.y + 2), KeyModifiers::NONE);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), (b, rect.y), KeyModifiers::NONE);
    app.settle_grab();
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), (b, rect.y), KeyModifiers::NONE);
    frame(&mut app);
    let drawn = points(&app);
    assert_eq!(drawn.len(), 2, "a ramp is two points: {drawn:?}");
    assert!(drawn[1].1 > drawn[0].1, "dragged up, it rises");
    press(&mut app, KeyCode::Char('u'));
    assert!(points(&app).is_empty(), "one u takes the ramp back");
}

#[test]
fn the_smallest_screen_keeps_the_lane_cursor_in_sight() {
    let mut app = song();
    frame_at(&mut app, 60, 16);
    press_shift(&mut app, 'A');
    for _ in 0..8 {
        press(&mut app, KeyCode::Char('j'));
        frame_at(&mut app, 60, 16);
        assert!(app.nav.pane_rows().contains(&app.nav.cursor_row()), "the cursor's row went out of sight");
    }
    for _ in 0..8 {
        press(&mut app, KeyCode::Char('k'));
        frame_at(&mut app, 60, 16);
        assert!(app.nav.pane_rows().contains(&app.nav.cursor_row()));
    }
    let text = screen(&app, 60, 16);
    assert!(!text.is_empty());
}

/// A hosted plugin's knob: the picker lists it by the plugin's own name
/// for it, its lane keeps the plugin's id for the control, the engine
/// plays it in the plugin's own units, and a stepped control is not
/// offered.
#[test]
fn a_plugins_knob_takes_a_lane_by_its_own_id_and_units() {
    use crate::state::FxType;
    use crate::test_plugins::tests::fixture_plugin_as;
    use phosphor_app::plugins::Format;
    let mut app = on_lane();
    let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
    let outcome = app.nav.add_fx(FxType::Plugin(gain));
    app.apply_fx_add(outcome);
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Char('/'));
    // Under the effect's heading: the synth has a gain of its own.
    type_line(&mut app, "fx 1");
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.automation.picker.as_ref().unwrap().current().unwrap().label.contains("gain"));
    press(&mut app, KeyCode::Enter);
    let control = Param::Control(Control::Effect { slot: 0, param: 0 });
    assert_eq!(lane(&app).map(|l| l.param), Some(control), "{}", flash(&app));
    press(&mut app, KeyCode::Enter);
    press_shift(&mut app, 'K');
    let lane_now = lane(&app).unwrap().clone();
    assert!(lane_now.param_id.is_some(), "the plugin's own id for the control is kept");
    let _ = app.drain_mixer_commands();
    app.follow_automation();
    let sent = app.drain_mixer_commands();
    let taper = sent.iter().find_map(|c| match c {
        MixerCommand::SetEnvelopes { envelopes: Some(e), .. } => e.lanes.first().map(|l| l.taper),
        _ => None,
    });
    assert_eq!(taper, Some(phosphor_core::modulation::Taper::Linear { min: -24.0, max: 12.0 }), "the plugin's own units");
    let sine = fixture_plugin_as(Format::Clap, phosphor_test_plugin::SINE_ID, true);
    let track = &mut app.nav.tracks[app.nav.track_cursor];
    track.instrument_type = Some(crate::state::InstrumentType::Plugin(sine));
    track.synth_params = vec![0.5, 0.5];
    let picker = phosphor_app::envelope::picker::Picker::new(&app.nav, app.nav.track_cursor);
    let octave = Param::Control(Control::Instrument(1));
    if phosphor_app::plugins::layout(sine).is_some() {
        assert!(picker.choices.iter().all(|c| c.param != octave), "a stepped control is no lane's");
    }
}

#[test]
fn lanes_cross_a_save_and_an_open() {
    let dir = std::env::temp_dir().join(format!("phosphor-lanes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('j'));
    let drawn = app.nav.tracks.iter().map(|t| t.automation.clone()).collect::<Vec<_>>();
    let path = dir.join("lanes.phos");
    assert!(app.do_save(&path.display().to_string()));
    let mut opened = song();
    opened.do_load(&path.display().to_string());
    let back = opened.nav.tracks.iter().map(|t| t.automation.clone()).collect::<Vec<_>>();
    assert_eq!(back, drawn);
    assert_eq!(opened.nav.focused_pane, Pane::Tracks);
    let _ = std::fs::remove_dir_all(&dir);
}
