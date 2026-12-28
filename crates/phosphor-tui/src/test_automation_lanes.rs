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
    app.nav.tracks[app.nav.track_cursor].volume = 0.25;
    app.follow_automation();
    assert!(lane(&app).unwrap().overridden);
    assert!(screen(&app, 120, 40).contains("off"), "the lane says it is off");
    press(&mut app, KeyCode::Backspace);
    assert!(!lane(&app).unwrap().overridden);
    assert!(flash(&app).contains("plays its automation again"));
}

/// Item: the first turn of an automated synth knob — one `l` on the
/// panel — reaches the engine and stays there: the lane taken off, the
/// control where the turn landed, the screen and the engine agreeing.
#[test]
fn one_press_on_an_automated_cutoff_lands_in_the_engine() {
    use phosphor_app::state::{ClipTab, ClipViewFocus};
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let cutoff = Param::Control(Control::Instrument(phosphor_dsp::synth::P_CUTOFF));
    let track = &mut app.nav.tracks[t];
    let at = phosphor_app::envelope::show_param(track, cutoff).unwrap();
    track.automation.get_mut(at).unwrap().write(0, 0.8);
    app.follow_automation();
    // The panel, its cursor on the cutoff.
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view_visible = true;
    app.nav.clip_view_target = None;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    app.nav.clip_view.synth_param_cursor = phosphor_dsp::synth::P_CUTOFF;
    let _ = app.drain_mixer_commands();
    press(&mut app, KeyCode::Char('l'));
    app.follow_automation();
    let sent = app.drain_mixer_commands();
    let shown = app.nav.tracks[t].synth_params[phosphor_dsp::synth::P_CUTOFF];
    assert!((shown - 0.8).abs() < 0.11, "the turn starts from the lane's 0.8, not the setting: {shown}");
    let last_set = sent.iter().rev().find_map(|c| match c {
        MixerCommand::SetParameter { param_index, value, .. } if *param_index == phosphor_dsp::synth::P_CUTOFF => Some(*value),
        _ => None,
    });
    assert_eq!(last_set.map(f32::to_bits), Some(shown.to_bits()), "the engine was told where the screen has it");
    let lanes_after = sent.iter().position(|c| matches!(c, MixerCommand::SetEnvelopes { .. }));
    let set_at = sent.iter().rposition(|c| matches!(c, MixerCommand::SetParameter { .. }));
    assert!(set_at < lanes_after, "the turn reaches the engine before the lane lets go to it");
    assert!(app.nav.tracks[t].automation.get(at).unwrap().overridden);
}

/// Item: a lane cleared and drawn again — the fader moved meanwhile — is
/// not grey: it was not there to see the move.
#[test]
fn a_lane_cleared_and_drawn_again_plays() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('k'));
    app.follow_automation();
    press_shift(&mut app, 'D');
    press(&mut app, KeyCode::Char('y'));
    app.follow_automation();
    app.nav.tracks[app.nav.track_cursor].volume = 0.4;
    app.follow_automation();
    press(&mut app, KeyCode::Char('k'));
    app.follow_automation();
    assert!(!lane(&app).unwrap().overridden, "drawn again, it plays");
    assert!(!screen(&app, 120, 40).contains(" off"), "no grey lane");
}

/// Item: with the update notice up, the first Esc on a lane hands the keys
/// back rather than waving the notice away.
#[test]
fn esc_on_a_lane_is_the_lanes_not_the_update_notices() {
    let mut app = on_lane();
    app.nav.update_available = Some("9.9.9".into());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.lane_has_keys(), "the lane kept the keys");
    assert!(!app.nav.update_dismissed, "the notice took the Esc");
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.cursor_on_lane(), "the second Esc goes back to the track");
}

/// Item: z and Z zoom the lanes from a lane row and from a lane with the
/// keys, as from a track's row.
#[test]
fn z_zooms_from_a_lane() {
    let mut app = on_lane();
    let bars = app.nav.timeline.bars;
    press(&mut app, KeyCode::Char('z'));
    assert!(app.nav.timeline.bars < bars, "z on a lane row did not zoom");
    press(&mut app, KeyCode::Enter);
    press_shift(&mut app, 'Z');
    assert_eq!(app.nav.timeline.bars, bars, "Z with the lane's keys did not zoom out");
}

/// Item: a section swapped on the ruler takes its automation along, and
/// one u puts music and curves back together.
#[test]
fn a_section_swapped_takes_its_curves_and_undoes_as_one() {
    use phosphor_app::state::arrange;
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let map = arrange::name_section(&app.nav.tempo, 0, "verse");
    let map = arrange::name_section(&map, BAR, "chorus");
    let sections = map.sections().to_vec();
    let map = map.with_sections(sections, Some(2 * BAR));
    app.change_tempo_map(map, "sections", None);
    // The verse holds the fader low, the chorus high.
    let track = &mut app.nav.tracks[t];
    let i = phosphor_app::envelope::shown_lane_made(track).unwrap();
    let lane_now = track.automation.get_mut(i).unwrap();
    lane_now.write(0, 0.2);
    lane_now.write(BAR - 1, 0.2);
    lane_now.write(BAR, 0.9);
    lane_now.write(2 * BAR - 1, 0.9);
    let before = lane(&app).unwrap().clone();
    app.nav.ruler.cursor = 0;
    let moved = app.nav.swap_sections(0, true).map(|m| m.at);
    assert!(moved.is_ok(), "{moved:?}");
    let after = lane(&app).unwrap();
    assert!((after.position_at(BAR / 2).unwrap() - 0.9).abs() < 1e-5, "the chorus's curve came first");
    assert!((after.position_at(BAR + BAR / 2).unwrap() - 0.2).abs() < 1e-5, "the verse's went after");
    // The same through the ruler's key, as one step back.
    app.nav.tracks[t].automation = phosphor_app::envelope::Lanes::default();
    app.nav.tracks[t].automation.add(before.clone());
    app.nav.ruler.open = true;
    app.nav.ruler.row = phosphor_app::state::ruler::RulerRow::Section;
    app.nav.ruler.cursor = 0;
    let swap = crossterm::event::KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT);
    assert!(app.handle_section_row_key(swap), "J is the sections row's");
    assert!((lane(&app).unwrap().position_at(BAR / 2).unwrap() - 0.9).abs() < 1e-5);
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(lane(&app).unwrap(), &before, "one u brings the curves back with the music");
}

/// Item: the loop editor's y and p carry the lanes' points with the music.
#[test]
fn the_loop_editors_copy_and_paste_carry_the_curves() {
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let track = &mut app.nav.tracks[t];
    let i = phosphor_app::envelope::shown_lane_made(track).unwrap();
    let lane_now = track.automation.get_mut(i).unwrap();
    lane_now.write(0, 0.1);
    lane_now.write(BAR / 2, 0.9);
    lane_now.write(BAR - 1, 0.1);
    let section = app.nav.yank_section(0, BAR);
    assert_eq!(section.lanes.len(), 1);
    app.nav.paste_section(&section, 2 * BAR, true);
    let l = lane(&app).unwrap();
    assert!((l.position_at(2 * BAR + BAR / 2).unwrap() - 0.9).abs() < 1e-5, "the peak was pasted");
    assert!((l.position_at(BAR + BAR / 2).unwrap() - 0.1).abs() < 1e-5, "the stretch between is untouched");
}

/// Item: an export of a song with an overridden lane plays the override,
/// as playback does.
#[test]
fn an_export_honours_an_override() {
    let mut app = on_lane();
    press(&mut app, KeyCode::Enter);
    press_shift(&mut app, 'J');
    app.follow_automation();
    app.nav.tracks[app.nav.track_cursor].volume = 0.9;
    app.follow_automation();
    assert!(lane(&app).unwrap().overridden);
    let song = phosphor_app::render::Song::of(&app.nav);
    let mut out = Vec::new();
    for track in &song.tracks {
        phosphor_app::envelope::commands(track, &mut out);
    }
    assert!(out.is_empty(), "the export would play the lane the player overrode");
}

/// Item: a hosted plugin's automated knob keeps the player's setting when
/// the track is rebuilt from the plugin's saved state — which holds
/// wherever the plugin last was, not the setting — and the song keeps the
/// setting beside the lane for an open.
#[test]
fn a_plugins_automated_setting_survives_a_rebuild_from_its_state() {
    use crate::state::FxType;
    use crate::test_plugins::tests::fixture_plugin_as;
    use phosphor_app::plugins::Format;
    let mut app = on_lane();
    let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
    let outcome = app.nav.add_fx(FxType::Plugin(gain));
    app.apply_fx_add(outcome);
    let t = app.nav.track_cursor;
    let control = Param::Control(Control::Effect { slot: 0, param: 0 });
    let track = &mut app.nav.tracks[t];
    // The setting the plugin — never having run a block here — does not
    // hold: its state reads back something else.
    track.fx_chain[0].params[0] = -6.0;
    let at = phosphor_app::envelope::show_param(track, control).unwrap();
    track.automation.get_mut(at).unwrap().write(0, 0.9);
    let saved = phosphor_app::envelope::session::to_session(&app.nav.tracks[t]);
    assert_eq!(saved[0].base, Some(-6.0), "the song keeps the player's setting beside the lane");
    app.duplicate_current_track();
    let copy = &app.nav.tracks[t + 1];
    assert_eq!(copy.fx_chain[0].params[0], -6.0, "the copy read the plugin's state over the setting");
}

#[test]
fn a_track_mute_lane_lights_the_mute_cell() {
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let track = &mut app.nav.tracks[t];
    let at = phosphor_app::envelope::show_param(track, Param::Mute).unwrap();
    track.automation.get_mut(at).unwrap().write(0, 1.0);
    app.follow_automation();
    assert!(app.nav.shows_muted(&app.nav.tracks[t]), "the mute lane has it muted: the cell lights");
    assert!(!app.nav.tracks[t].muted, "the player's switch is untouched");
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
    assert!(!app.nav.any_lane_overridden(), "{}", flash(&app));
    assert!(!screen(&app, 120, 40).lines().next().unwrap().contains("auto"));
    // The mixer reads the lane's level, not the fader's 0.9, with its mark.
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('4'));
    app.follow_automation();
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

/// The first track with a volume lane at `place` on its fader's travel,
/// its fader at 0 dB, and the mixer up with that fader held — or no lane
/// at all, for the strides as they are with nothing automated.
fn fader_held(place: Option<f32>) -> App {
    use phosphor_app::state::mixer_view::MixControl;
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let track = &mut app.nav.tracks[t];
    track.volume = 1.0;
    if let Some(place) = place {
        let at = envelope::show_param(track, Param::Control(Control::Volume)).unwrap();
        track.automation.get_mut(at).unwrap().write(0, place);
    }
    app.nav.sync_tracks_to_audio();
    app.follow_automation();
    app.nav.mixer.open = true;
    app.nav.mixer.control = Some(MixControl::Fader);
    app.nav.mixer.held = true;
    app
}

/// Item A: every stride on an automated fader — H, L, J, K — turns it
/// from where its lane has it, by the stride's own size, never from the
/// fader's old setting: the lane at a low level and the setting at 0 dB, a
/// stride down lands a stride under the lane, not six decibels under 0.
/// And the turn is landed as soon as its undo step is taken.
#[test]
fn every_stride_turns_an_automated_fader_from_its_lane() {
    let place = 0.3;
    for key in ['H', 'L', 'J', 'K'] {
        let mut plain = fader_held(None);
        press_shift(&mut plain, key);
        let t = plain.nav.track_cursor;
        let mut app = fader_held(Some(place));
        let taper = envelope::taper(&app.nav.tracks[t], Param::Control(Control::Volume)).unwrap();
        let turn = taper.position(plain.nav.tracks[t].volume) - taper.position(1.0);
        assert!(turn.abs() > 0.1, "{key}: a stride this size was the old rule's jump");
        press_shift(&mut app, key);
        let landed = app.nav.tracks[t].volume;
        let wanted = taper.value((place + turn).clamp(0.0, 1.0));
        assert!((landed - wanted).abs() < 1e-5, "{key}: landed at {landed}, a stride from the lane is {wanted}");
        assert!(lane(&app).unwrap().overridden, "{key}: the stride did not take the fader off its lane");
    }
}

/// Item G: the undo step a turn takes holds where the turn landed, so a
/// redo puts back what was heard.
#[test]
fn a_redo_puts_back_where_a_turn_landed() {
    let mut app = fader_held(Some(0.3));
    let t = app.nav.track_cursor;
    press_shift(&mut app, 'H');
    // A frame goes by: what is heard is where the turn landed.
    app.follow_automation();
    let landed = app.nav.tracks[t].volume;
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.nav.tracks[t].volume, 1.0, "the undo put the fader back");
    // What was heard before the turn: the lane, playing again.
    assert!(!lane(&app).unwrap().overridden, "the undo left the lane overridden");
    press_ctrl(&mut app, 'r');
    assert_eq!(app.nav.tracks[t].volume.to_bits(), landed.to_bits(), "the redo is not what was heard");
    assert!(lane(&app).unwrap().overridden, "the redo did not take the fader off its lane again");
}

/// A paste onto a panel goes where it is put: a pasted control a lane
/// plays is taken off it at the pasted value, not turned from the lane's
/// place (setting 0.3, lane 0.8, paste 0.35 is 0.35, never 0.85).
#[test]
fn a_panel_paste_goes_where_it_is_put() {
    use crate::state::InstrumentType;
    use crate::test_mouse_controls::panel_app;
    let mut app = panel_app(InstrumentType::Synth);
    let t = app.nav.track_cursor;
    let param = 2;
    let control = Param::Control(Control::Instrument(param));
    app.nav.tracks[t].synth_params[param] = 0.3;
    let at = envelope::show_param(&mut app.nav.tracks[t], control).unwrap();
    app.nav.tracks[t].automation.get_mut(at).unwrap().write(0, 0.8);
    app.follow_automation();
    app.paste_panel_range(param, &[0.35]);
    app.follow_automation();
    assert_eq!(app.nav.tracks[t].synth_params[param], 0.35, "the paste was taken as a turn");
    assert!(app.nav.tracks[t].automation.get(at).unwrap().overridden);
    // Undone, the lane has the control again, as before the paste.
    app.perform_undo();
    assert_eq!(app.nav.tracks[t].synth_params[param], 0.3);
    assert!(!app.nav.tracks[t].automation.get(at).unwrap().overridden, "the undone paste kept the lane off");
}

/// Item A: a mouse drag of six cells on an automated knob, all in one
/// frame, turns it six steps from where its lane has it.
#[test]
fn a_long_drag_in_one_frame_turns_from_the_lane() {
    use crate::state::InstrumentType;
    use crate::test_mouse::spot;
    use crate::test_mouse_controls::panel_app;
    use crate::ui::hit::Control as Hit;
    let param = 2;
    let drag = |app: &mut App| {
        let (x, y) = spot(app, Target::Control(Hit::Inst(param)));
        mouse(app, MouseEventKind::Down(MouseButton::Left), (x, y), KeyModifiers::NONE);
        for up in 1..=6 {
            mouse(app, MouseEventKind::Drag(MouseButton::Left), (x, y - up), KeyModifiers::NONE);
        }
        mouse(app, MouseEventKind::Up(MouseButton::Left), (x, y - 6), KeyModifiers::NONE);
    };
    let mut plain = panel_app(InstrumentType::Synth);
    let before = plain.nav.current_track().unwrap().synth_params[param];
    drag(&mut plain);
    let after = plain.nav.current_track().unwrap().synth_params[param];
    let mut app = panel_app(InstrumentType::Synth);
    let t = app.nav.track_cursor;
    let control = Param::Control(Control::Instrument(param));
    let taper = envelope::taper(&app.nav.tracks[t], control).expect("a knob with a lane");
    let turn = taper.position(after) - taper.position(before);
    assert!(turn.abs() > 0.02, "the drag turned nothing: {before} to {after}");
    let place = if taper.position(before) > 0.5 { 0.1 } else { 0.9 };
    let at = envelope::show_param(&mut app.nav.tracks[t], control).unwrap();
    app.nav.tracks[t].automation.get_mut(at).unwrap().write(0, place);
    app.follow_automation();
    drag(&mut app);
    app.follow_automation();
    let landed = app.nav.tracks[t].synth_params[param];
    let wanted = taper.value((place + turn).clamp(0.0, 1.0));
    assert!((landed - wanted).abs() < 1e-4, "landed at {landed}, six steps from the lane is {wanted}");
    assert!(app.nav.tracks[t].automation.get(at).unwrap().overridden);
}

/// Item B: picking a factory patch on a track whose knobs a lane plays
/// overrides none of them, though the patch moves their settings.
#[test]
fn a_factory_patch_leaves_the_lanes_playing() {
    use crate::state::InstrumentType;
    use crate::test_mouse_controls::panel_app;
    let mut app = panel_app(InstrumentType::Synth);
    let t = app.nav.track_cursor;
    let knobs: Vec<usize> = (phosphor_dsp::synth::P_CUTOFF..phosphor_dsp::synth::P_CUTOFF + 8)
        .filter(|&i| envelope::taper(&app.nav.tracks[t], Param::Control(Control::Instrument(i))).is_ok())
        .collect();
    for &i in &knobs {
        let at = envelope::show_param(&mut app.nav.tracks[t], Param::Control(Control::Instrument(i))).unwrap();
        app.nav.tracks[t].automation.get_mut(at).unwrap().write(0, 0.5);
    }
    app.follow_automation();
    app.nav.clip_view.synth_param_cursor = phosphor_dsp::synth::P_PATCH;
    let before = app.nav.tracks[t].synth_params.clone();
    let mut moved = false;
    for _ in 0..6 {
        press(&mut app, KeyCode::Char('l'));
        app.follow_automation();
        moved |= knobs.iter().any(|&i| app.nav.tracks[t].synth_params[i] != before[i]);
    }
    assert!(moved, "no patch moved an automated knob: the test proves nothing");
    assert!(app.nav.tracks[t].automation.iter().all(|l| !l.overridden), "a patch overrode a lane");
}

/// Item E: sections swapped back and forth keep their curves, and the
/// lanes stop growing after the first swap puts points on the edges.
#[test]
fn swaps_back_and_forth_do_not_pile_up_points() {
    use phosphor_app::state::arrange;
    let mut app = on_lane();
    let t = app.nav.track_cursor;
    let map = arrange::name_section(&app.nav.tempo, 0, "verse");
    let map = arrange::name_section(&map, BAR, "chorus");
    let sections = map.sections().to_vec();
    app.change_tempo_map(map.with_sections(sections, Some(2 * BAR)), "sections", None);
    let track = &mut app.nav.tracks[t];
    let i = envelope::shown_lane_made(track).unwrap();
    let lane_now = track.automation.get_mut(i).unwrap();
    lane_now.write(BAR / 2, 0.2);
    lane_now.write(BAR + BAR / 2, 0.9);
    lane_now.points[0].bend = -0.6;
    let original = lane(&app).unwrap().clone();
    let mut counts = Vec::new();
    for _ in 0..4 {
        app.nav.swap_sections(0, true).unwrap();
        counts.push(lane(&app).unwrap().points.len());
    }
    assert_eq!(counts[1], counts[3], "the points grow with every swap: {counts:?}");
    let back = lane(&app).unwrap();
    let worst = (0..2 * BAR).map(|t| (back.position_at(t).unwrap() - original.position_at(t).unwrap()).abs()).fold(0.0f32, f32::max);
    assert!(worst <= envelope::sections::SPLIT_TOLERANCE, "four swaps changed the curve by {worst}");
    // A brace over a stretch the lane only holds a value through, with no
    // music: x says there is nothing, and the lane is bit for bit as it was.
    let kept = lane(&app).unwrap().clone();
    app.nav.loop_editor.set_region(6 * BAR, 7 * BAR);
    app.cut_loop_section();
    assert!(flash(&app).contains("nothing between the markers"), "{}", flash(&app));
    assert_eq!(lane(&app).unwrap(), &kept);
    assert_eq!(lane(&app).unwrap().points.len(), kept.points.len());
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
