//! Journeys recording knob moves into automation lanes: the transport's
//! `write` cell and Space A, a sweep of the panel's cutoff while the song
//! plays, its one undo step, `u` scrapping a run, the mode, a learned
//! fader picking up a playing lane, and the cell on the smallest screen.

use crossterm::event::KeyCode;

use phosphor_app::envelope::{self, record::Mode, Param};
use phosphor_app::lfo::Target as Control;
use phosphor_app::state::{ClipTab, ClipViewFocus, Pane, TrackElement};
use phosphor_core::transport::Transport;

use crate::app::App;
use crate::test_midi_learn::tests::Controller;
use crate::test_mouse::app as song;
use crate::test_support::{press, press_ctrl, press_shift, screen};

const BAR: i64 = 4 * Transport::PPQ;

fn cutoff() -> Param {
    Param::Control(Control::Instrument(phosphor_dsp::synth::P_CUTOFF))
}

fn flash(app: &App) -> String {
    app.live_status().unwrap_or_default().to_string()
}

/// Space, then a capital.
fn space(app: &mut App, letter: char) {
    press(app, KeyCode::Char(' '));
    press_shift(app, letter);
}

/// The first track's instrument panel with the cursor on the cutoff.
fn on_cutoff(app: &mut App) {
    app.nav.focus_pane(Pane::ClipView);
    app.nav.clip_view_visible = true;
    app.nav.clip_view_target = None;
    app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
    app.nav.clip_view.clip_tab = ClipTab::InstConfig;
    app.nav.clip_view.synth_param_cursor = phosphor_dsp::synth::P_CUTOFF;
}

/// The song playing from `tick`, a frame gone by.
fn play_from(app: &mut App, tick: i64) {
    app.engine.transport.set_position(tick);
    app.engine.transport.play();
    app.follow_automation();
}

/// The points of the lane on `param` of the cursor's track.
fn points(app: &App, param: Param) -> Vec<(i64, f32)> {
    let Some(track) = app.nav.current_track() else { return Vec::new() };
    envelope::find_live(track, param)
        .and_then(|at| track.automation.get(at))
        .map_or(Vec::new(), |lane| lane.points.iter().map(|p| (p.tick, p.position)).collect())
}

/// Space A arms, the cell says the mode, `l` on the cutoff while the song
/// plays writes a lane and leaves the knob's setting, the stop makes one
/// undo step, and `u` and Ctrl+R take it back and forth.
#[test]
fn a_cutoff_swept_while_writing_is_recorded_as_one_step() {
    let mut app = song();
    space(&mut app, 'A');
    assert!(app.nav.automation.record.armed);
    assert!(flash(&app).starts_with("write automation on (touch)"), "{}", flash(&app));
    assert!(screen(&app, 140, 40).contains("touch"), "the cell says the mode");
    on_cutoff(&mut app);
    let t = app.nav.track_cursor;
    let setting = app.nav.tracks[t].synth_params[phosphor_dsp::synth::P_CUTOFF];
    let steps = app.nav.undo_stack.done().len();
    play_from(&mut app, BAR);
    for k in 1..=6 {
        app.engine.transport.set_position(BAR + k * 120);
        press(&mut app, KeyCode::Char('l'));
    }
    assert_eq!(app.nav.tracks[t].synth_params[phosphor_dsp::synth::P_CUTOFF], setting, "the setting stays the player's");
    let drawn = points(&app, cutoff());
    assert!(drawn.len() >= 2, "{drawn:?}");
    assert!(drawn.last().unwrap().1 > drawn.first().unwrap().1, "the sweep rises: {drawn:?}");
    assert_eq!(app.nav.undo_stack.done().len(), steps, "no step for each press");
    app.follow_automation();
    assert!(flash(&app).starts_with("writing cutoff (touch)"), "{}", flash(&app));
    app.engine.transport.stop();
    app.follow_automation();
    assert_eq!(app.nav.undo_stack.done().len(), steps + 1);
    assert_eq!(app.nav.undo_stack.done().last().unwrap().label, "record automation");
    assert!(flash(&app).starts_with("recorded cutoff on"), "{}", flash(&app));
    let recorded = points(&app, cutoff());
    press(&mut app, KeyCode::Char('u'));
    assert!(points(&app, cutoff()).is_empty(), "one u takes the whole run back");
    press_ctrl(&mut app, 'r');
    assert_eq!(points(&app, cutoff()), recorded);
}

/// `u` while the song still plays scraps what the run wrote, and the run
/// carries on, still armed.
#[test]
fn u_while_writing_scraps_the_run_and_stays_armed() {
    let mut app = song();
    space(&mut app, 'A');
    on_cutoff(&mut app);
    play_from(&mut app, 0);
    for k in 1..=3 {
        app.engine.transport.set_position(k * 200);
        press(&mut app, KeyCode::Char('l'));
    }
    assert!(!points(&app, cutoff()).is_empty());
    press(&mut app, KeyCode::Char('u'));
    assert!(points(&app, cutoff()).is_empty());
    assert_eq!(flash(&app), "scrapped this run's automation \u{00b7} still armed");
    assert!(app.nav.automation.record.armed && app.nav.automation.record.writing());
    // Writing goes on from there.
    app.engine.transport.set_position(BAR);
    press(&mut app, KeyCode::Char('l'));
    assert!(!points(&app, cutoff()).is_empty());
}

/// Space W flips the mode and the cell shows it; Enter on the cell
/// disarms, and a stopped song writes nothing.
#[test]
fn the_mode_and_the_cell() {
    let mut app = song();
    space(&mut app, 'W');
    assert_eq!(app.nav.automation.record.mode, Mode::Latch);
    assert!(flash(&app).starts_with("write mode: latch"));
    space(&mut app, 'A');
    assert!(screen(&app, 140, 40).contains("latch"));
    // The cell, by the keys: h/l onto it, Enter.
    app.nav.focus_pane(Pane::Transport);
    app.nav.transport_ui.element = phosphor_app::state::TransportElement::Write;
    press(&mut app, KeyCode::Enter);
    assert!(!app.nav.automation.record.armed);
    assert_eq!(flash(&app), "write automation off");
    assert!(screen(&app, 140, 40).contains("write"), "off, it says what it is");
    space(&mut app, 'W');
    assert_eq!(app.nav.automation.record.mode, Mode::Touch);
}

/// Armed, the cell holds its place on the smallest screen: it is never
/// writing out of sight.
#[test]
fn the_armed_cell_stays_on_the_smallest_screen() {
    let mut app = song();
    space(&mut app, 'A');
    for (w, h) in [(60, 16), (61, 17), (80, 24), (100, 30)] {
        assert!(screen(&app, w, h).contains("touch"), "the armed cell dropped at {w}x{h}");
    }
}

/// A learned fader on a volume a lane plays, while writing: it picks up
/// the value heard before it writes — no jump written into the song.
#[test]
fn a_learned_fader_picks_up_a_playing_lane_while_writing() {
    let mut app = crate::app::App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(phosphor_app::state::InstrumentType::Synth);
    let faders = Controller::plug(&app, "Test Faders");
    app.nav.focus_pane(Pane::Tracks);
    app.nav.track_selected = true;
    app.nav.track_element = TrackElement::Volume;
    let t = app.nav.track_cursor;
    let volume = Param::Control(Control::Volume);
    let at = envelope::show_param(&mut app.nav.tracks[t], volume).unwrap();
    app.nav.tracks[t].automation.get_mut(at).unwrap().write(0, 0.7);
    app.follow_automation();
    press_shift(&mut app, 'M');
    faders.cc(&mut app, 7, 0);
    space(&mut app, 'A');
    play_from(&mut app, 0);
    app.engine.transport.set_position(BAR);
    faders.cc(&mut app, 7, 5);
    assert_eq!(points(&app, volume), [(0, 0.7)], "the far-off fader wrote a jump");
    assert!(flash(&app).contains("pick it up"), "{}", flash(&app));
    // Up through the value heard: from there it writes, from where it is.
    for p in 6..=127 {
        app.engine.transport.set_position(BAR + i64::from(p) * 10);
        faders.cc(&mut app, 7, p);
    }
    let drawn = points(&app, volume);
    assert!(drawn.len() > 1, "{drawn:?}");
    let first_written = drawn.iter().find(|&&(tick, _)| tick > 0).map(|&(_, v)| v).unwrap();
    assert!((first_written - 0.7).abs() < 0.05, "it took over near the value heard, not with a jump: {drawn:?}");
    assert!(!app.nav.tracks[t].automation.get(at).unwrap().overridden, "written over, the lane plays");
}
