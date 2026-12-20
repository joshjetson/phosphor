//! Keys and clicks together: a click in a mode leaves it the way its key
//! out does, losing nothing, and then does its job; a held control is let
//! go; the computer keyboard stays on; and the keys carry on from whatever
//! a click left the cursor on.

use crossterm::event::{KeyCode, KeyModifiers};

use phosphor_app::state::{InstrumentType, TrackElement};
use phosphor_app::surface::binding::{Chord, Key};

use crate::app::App;
use crate::test_mouse::{app, click, frame, space, state, H, W};
use crate::test_mouse_controls::panel_app;
use crate::test_support::{press, press_ctrl, press_with, type_line};
use crate::ui::hit::{Control, Target};

#[test]
fn a_click_lets_the_loop_brace_go_with_the_brace_kept_and_acts() {
    let mut app = app();
    space(&mut app, 'l');
    assert!(app.nav.loop_editor.active);
    let brace = (app.nav.loop_editor.start, app.nav.loop_editor.end, app.nav.loop_editor.enabled);
    frame(&mut app);
    let second = app.nav.next_shown(app.nav.track_cursor).unwrap();
    click(&mut app, Target::Track(second, TrackElement::Label));
    assert!(!app.nav.loop_editor.active, "the brace still has the keys");
    assert_eq!((app.nav.loop_editor.start, app.nav.loop_editor.end, app.nav.loop_editor.enabled), brace);
    assert_eq!((app.nav.track_cursor, app.nav.track_selected), (second, true));
}

#[test]
fn a_click_puts_a_carried_ruler_point_down_as_its_one_undo_step() {
    let mut app = app();
    // A tempo change at bar 2, picked up and carried to bar 3.
    space(&mut app, 't');
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Char('a'));
    type_line(&mut app, "130");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(app.nav.ruler.held);
    press(&mut app, KeyCode::Char('l'));
    let (map, steps) = (app.nav.tempo.clone(), app.nav.undo_stack.done().len());
    frame(&mut app);
    let second = app.nav.next_shown(app.nav.track_cursor).unwrap();
    click(&mut app, Target::Track(second, TrackElement::Label));
    assert!(!app.nav.ruler.open && !app.nav.ruler.held);
    assert!(app.held_edit.is_none(), "the carry's undo step was left open");
    assert_eq!(app.nav.tempo, map, "the carried point did not stay where it was put");
    assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "the carry is not one step");
}

#[test]
fn a_click_calls_off_a_waiting_learn_and_acts() {
    let mut app = app();
    let first = app.nav.track_cursor;
    click(&mut app, Target::Track(first, TrackElement::Volume));
    press(&mut app, KeyCode::Char('M'));
    assert!(app.nav.midi_learn.armed.is_some());
    frame(&mut app);
    let second = app.nav.next_shown(first).unwrap();
    click(&mut app, Target::Track(second, TrackElement::Label));
    assert!(app.nav.midi_learn.armed.is_none());
    assert_eq!((app.nav.track_cursor, app.nav.track_selected), (second, true));
}

#[test]
fn a_click_lets_go_of_a_held_fader_with_its_level_kept_and_acts() {
    let mut app = app();
    let first = app.nav.track_cursor;
    click(&mut app, Target::Track(first, TrackElement::Volume));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('h'));
    assert!(app.nav.element_locked);
    let level = app.nav.tracks[first].volume;
    frame(&mut app);
    let second = app.nav.next_shown(first).unwrap();
    click(&mut app, Target::Track(second, TrackElement::Label));
    assert!(!app.nav.element_locked);
    assert_eq!(app.nav.tracks[first].volume, level);
    assert_eq!(app.nav.track_cursor, second);
}

/// Ctrl+K stays on under the mouse, as Ableton's computer keyboard does:
/// a click on S solos — `s` is a note while the keys play — and the
/// letters go on playing after.
#[test]
fn the_computer_keyboard_stays_on_while_clicks_act() {
    let mut app = app();
    press_ctrl(&mut app, 'k');
    assert!(app.nav.computer_keys.on);
    assert!(app.nav.computer_keys.find('s').is_some(), "s is not a note here, so this proves nothing");
    frame(&mut app);
    let first = app.nav.track_cursor;
    click(&mut app, Target::Track(first, TrackElement::Solo));
    assert!(app.nav.tracks[first].soloed, "the click played s instead of soloing");
    assert!(app.nav.computer_keys.on, "the click turned the keyboard off");
    // A typed s is still a note: the solo stays as it is.
    press(&mut app, KeyCode::Char('s'));
    assert!(app.nav.tracks[first].soloed);
    assert!(app.nav.computer_keys.on);
}

/// Under Ctrl+K the bottom bar's hints are the keyboard's own keys: each
/// one clicked does what pressing it does — esc leaves, z/x the octave.
#[test]
fn under_the_computer_keyboard_each_hint_is_its_key() {
    let keys_on = || {
        let mut app = app();
        press_ctrl(&mut app, 'k');
        // The words that greet the keyboard give way to its hints.
        app.status_message = None;
        frame(&mut app);
        app
    };
    let look = |app: &App| {
        let keys = &app.nav.computer_keys;
        format!("{} on={} base={} vel={}", state(app), keys.on, keys.base, keys.velocity)
    };
    let shown = keys_on();
    let mut hints: Vec<(KeyCode, KeyModifiers)> = Vec::new();
    for y in 0..H {
        for x in 0..W {
            if let Some((_, Target::Key(code, modifiers))) = shown.mouse.hits.at(x, y) {
                if !hints.contains(&(code, modifiers)) {
                    hints.push((code, modifiers));
                }
            }
        }
    }
    assert!(hints.contains(&(KeyCode::Esc, KeyModifiers::NONE)), "no esc hint under ctrl+k: {hints:?}");
    for (code, modifiers) in hints {
        let mut clicked = keys_on();
        click(&mut clicked, Target::Key(code, modifiers));
        let mut keyed = keys_on();
        press_with(&mut keyed, code, modifiers);
        frame(&mut keyed);
        assert_eq!(look(&clicked), look(&keyed), "the {code:?} hint is not its key");
    }
}

/// The deck's Back leaves the computer keyboard, as Esc does; its other
/// keys do their jobs and are never notes.
#[test]
fn the_decks_back_leaves_the_computer_keyboard() {
    let mut app = app();
    let first = app.nav.track_cursor;
    press(&mut app, KeyCode::Enter);
    press_ctrl(&mut app, 'k');
    assert!(app.nav.computer_keys.on);
    app.press_chord(Chord::ch('m'));
    assert!(app.nav.tracks[first].muted, "the deck's m played a note");
    assert!(app.nav.computer_keys.on);
    app.press_chord(Chord::key(Key::Esc));
    assert!(!app.nav.computer_keys.on, "Back left the keyboard on");
}

#[test]
fn the_keys_carry_on_from_a_clicked_track() {
    let mut clicked = app();
    let second = clicked.nav.next_shown(clicked.nav.track_cursor).unwrap();
    click(&mut clicked, Target::Track(second, TrackElement::Label));
    press(&mut clicked, KeyCode::Char('l'));

    let mut keyed = app();
    press(&mut keyed, KeyCode::Char('j'));
    press(&mut keyed, KeyCode::Enter);
    press(&mut keyed, KeyCode::Char('l'));
    assert_eq!(state(&clicked), state(&keyed));
}

#[test]
fn the_keys_carry_on_from_a_clicked_knob() {
    let mut clicked = panel_app(InstrumentType::Synth);
    click(&mut clicked, Target::Control(Control::Inst(2)));
    press(&mut clicked, KeyCode::Down);

    let mut keyed = panel_app(InstrumentType::Synth);
    for _ in 0..3 {
        press(&mut keyed, KeyCode::Char('j'));
    }
    assert_eq!(clicked.nav.clip_view.synth_param_cursor, keyed.nav.clip_view.synth_param_cursor);
    assert_eq!(state(&clicked), state(&keyed));
}
