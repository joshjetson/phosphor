//! The arrow keys are h, j, k and l, and Shift with an arrow is the
//! capital wherever the capitals move something: each case here is pressed
//! both ways and must land in the same place.

use crossterm::event::{KeyCode, KeyModifiers};

use phosphor_app::sampler::MapMode;
use phosphor_app::state::{InstrumentType, Pane, TrackElement};
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::test_mouse::{app, space};
use crate::test_mouse_controls::panel_app;
use crate::test_mouse_edit::roll_app;
use crate::test_support::{press, press_shift, press_with};

/// Shift and `arrow` on one `build`, `letter` with Shift on another: the
/// same `look` afterwards — and the letter moved something.
fn same(build: impl Fn() -> App, arrow: KeyCode, letter: char, look: impl Fn(&App) -> String) {
    let mut arrowed = build();
    press_with(&mut arrowed, arrow, KeyModifiers::SHIFT);
    let mut lettered = build();
    press_shift(&mut lettered, letter);
    assert_ne!(look(&build()), look(&lettered), "{letter} moved nothing, so this proves nothing");
    assert_eq!(look(&arrowed), look(&lettered), "shift+{arrow:?} is not {letter}");
}

/// The tracks pane with the first track's fader held.
fn fader_app() -> App {
    let mut app = app();
    app.nav.track_selected = true;
    app.nav.track_element = TrackElement::Volume;
    app.nav.element_locked = true;
    app
}

fn sampler_app() -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.create_instrument_track(InstrumentType::Sampler);
    app.nav.focused_pane = Pane::ClipView;
    app
}

fn pad_cursor(app: &App) -> String {
    let sampler = app.nav.current_track().unwrap().sampler.as_deref().unwrap();
    format!("{} {:?} knob {}", sampler.cursor, sampler.mode, app.nav.clip_view.sampler.knob)
}

#[test]
fn shift_and_an_arrow_strides_a_held_fader_as_h_and_l() {
    let level = |app: &App| format!("{:.3}", app.nav.tracks[app.nav.track_cursor].volume);
    same(fader_app, KeyCode::Left, 'H', level);
    same(fader_app, KeyCode::Right, 'L', level);
}

#[test]
fn shift_and_up_or_down_widen_the_track_selection_as_j_and_k() {
    let selection = |app: &App| format!("{:?}", app.nav.track_selection());
    same(app, KeyCode::Down, 'J', selection);
}

#[test]
fn shift_and_up_or_down_leap_the_loop_brace_as_j_and_k() {
    let braced = || {
        let mut app = app();
        space(&mut app, 'l');
        app
    };
    let brace = |app: &App| format!("{} {}", app.nav.loop_editor.start, app.nav.loop_editor.end);
    same(braced, KeyCode::Down, 'J', brace);
}

#[test]
fn shift_and_left_or_right_highlight_the_piano_roll_as_h_and_l() {
    let roll = || roll_app(&[(60, 0, 240)]);
    let highlight = |app: &App| format!("{:?}", app.nav.clip_view.piano_roll.highlight_range());
    same(roll, KeyCode::Right, 'L', highlight);
}

#[test]
fn shift_and_left_or_right_stride_a_panel_knob_as_h_and_l() {
    let panel = || panel_app(InstrumentType::Synth);
    let params = |app: &App| format!("{:?}", app.nav.current_track().unwrap().synth_params);
    same(panel, KeyCode::Right, 'L', params);
}

#[test]
fn shift_and_left_or_right_walk_the_pads_an_octave_as_h_and_l() {
    same(sampler_app, KeyCode::Right, 'L', pad_cursor);
}

/// Ctrl and Shift with an arrow is not the capital: on a held clip it is
/// Ctrl's front trim, never the right edge.
#[test]
fn ctrl_and_shift_with_an_arrow_is_not_the_capital() {
    let held = || {
        let mut app = app();
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(1);
        app.nav.element_locked = true;
        app
    };
    let clip = |app: &App| {
        let c = &app.nav.tracks[app.nav.track_cursor].clips[1];
        format!("{} {}", c.start_tick, c.length_ticks)
    };
    let mut both = held();
    press_with(&mut both, KeyCode::Right, KeyModifiers::CONTROL | KeyModifiers::SHIFT);
    let mut ctrl = held();
    press_with(&mut ctrl, KeyCode::Right, KeyModifiers::CONTROL);
    assert_ne!(clip(&held()), clip(&ctrl), "ctrl+→ trimmed nothing, so this proves nothing");
    assert_eq!(clip(&both), clip(&ctrl));
}

/// On the pad map K switches pads and keys, and an arrow never switches
/// a mode: Shift and ↑ there is the arrow.
#[test]
fn shift_and_up_on_the_pad_map_is_the_arrow_not_k() {
    let mut arrowed = sampler_app();
    press_with(&mut arrowed, KeyCode::Up, KeyModifiers::SHIFT);
    let mut plain = sampler_app();
    press(&mut plain, KeyCode::Up);
    assert_eq!(pad_cursor(&arrowed), pad_cursor(&plain));
    let sampler = arrowed.nav.current_track().unwrap().sampler.as_deref().unwrap();
    assert_eq!(sampler.mode, MapMode::Pads);
}
