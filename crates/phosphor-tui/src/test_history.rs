//! The undo history behind Space+Z, driven through the keys: opening and
//! closing it, a jump back and forward through the undo funnel with one
//! message, the undone rows a new edit drops, the refusal while recording,
//! and the card on the smallest terminal.

use crossterm::event::KeyCode;
use phosphor_core::EngineConfig;

use crate::app::App;
use crate::state::undo::UndoScope;
use crate::test_support::{press, press_ctrl, press_shift, screen};

/// Every step is a rename of the first track, labelled with its number, so
/// the track's name says where the song is.
const NAMES: [&str; 6] = ["one", "two", "three", "four", "five", "six"];

fn app_with_steps(n: usize) -> App {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    for name in NAMES.iter().take(n) {
        rename(&mut app, name);
    }
    app
}

fn rename(app: &mut App, name: &'static str) {
    let before = app.nav.undo_checkpoint(UndoScope::TrackName { track_idx: 0 });
    app.nav.tracks[0].name = name.to_string();
    app.nav.commit_undo(before, name);
}

fn open_history(app: &mut App) {
    press(app, KeyCode::Char(' '));
    press(app, KeyCode::Char('z'));
}

fn status(app: &App) -> String {
    app.status_message.as_ref().map(|(text, _)| text.clone()).unwrap_or_default()
}

#[test]
fn space_z_opens_and_closes_it_and_an_empty_song_says_so() {
    let mut app = app_with_steps(0);
    open_history(&mut app);
    assert!(!app.nav.history.open, "opened on nothing");
    assert_eq!(status(&app), "nothing to undo yet");

    rename(&mut app, "one");
    open_history(&mut app);
    assert!(app.nav.history.open);
    open_history(&mut app);
    assert!(!app.nav.history.open, "Space+Z again left it open");
    open_history(&mut app);
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.history.open, "Esc left it open");
}

/// Enter three rows down is three undos — the song is where three presses
/// of `u` would leave it — said once, and the card stays up on the new now.
#[test]
fn a_jump_back_is_n_undos_and_one_message() {
    let mut app = app_with_steps(5);
    open_history(&mut app);
    for _ in 0..3 {
        press(&mut app, KeyCode::Char('j'));
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.tracks[0].name, "two");
    assert_eq!(status(&app), "back 3 steps to \"two\" \u{00b7} an edit now drops the 3 above");
    assert!(app.nav.history.open, "the card closed after the jump");
    assert_eq!(app.nav.history.cursor(&app.nav.undo_stack), 3, "the cursor is not on the new now");

    // Up two rows is forward two: the passed-over steps are still there.
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Char('k'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.tracks[0].name, "four");
    assert_eq!(status(&app), "forward 2 steps to \"four\"");

    press(&mut app, KeyCode::Enter);
    assert_eq!(status(&app), "already here");

    // G is the bottom: the song as opened.
    press_shift(&mut app, 'G');
    press(&mut app, KeyCode::Enter);
    assert_ne!(app.nav.tracks[0].name, "one", "the start still holds the first rename");
    assert_eq!(status(&app), "back to the start \u{00b7} 5 steps undone");
}

/// After a jump back, a new edit drops the undone rows — the stack's own
/// rule — and the cursor follows to the new step.
#[test]
fn a_new_edit_drops_the_undone_rows() {
    let mut app = app_with_steps(4);
    open_history(&mut app);
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.undo_stack.undone().len(), 2);

    rename(&mut app, "five");
    assert!(app.nav.undo_stack.undone().is_empty(), "the undone steps survived a new edit");
    assert_eq!(app.nav.history.cursor(&app.nav.undo_stack), 0, "the cursor did not follow to now");
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("history \u{00b7} 3 steps"), "header:\n{shown}");
    assert!(!shown.contains("redo"), "a dropped step is still listed:\n{shown}");
}

/// `u` and Ctrl+R inside the card step once and bring the cursor to now,
/// even when the song lands back on a state the cursor had seen.
#[test]
fn u_and_ctrl_r_step_and_the_cursor_follows() {
    let mut app = app_with_steps(3);
    open_history(&mut app);
    press_shift(&mut app, 'G');
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.nav.tracks[0].name, "two");
    assert_eq!(app.nav.history.cursor(&app.nav.undo_stack), 1);
    press_ctrl(&mut app, 'r');
    assert_eq!(app.nav.tracks[0].name, "three");
    assert_eq!(app.nav.history.cursor(&app.nav.undo_stack), 0);
    assert!(app.nav.history.open);
}

/// While the transport records, the list is to look at: Enter refuses in
/// words and the song does not move.
#[test]
fn recording_refuses_the_jump() {
    let mut app = app_with_steps(3);
    open_history(&mut app);
    press(&mut app, KeyCode::Char('j'));
    app.engine.transport.toggle_record();
    app.engine.transport.play();
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.tracks[0].name, "three", "jumped mid-take");
    assert_eq!(status(&app), "stop recording to jump \u{00b7} u still scraps the pass");
    app.engine.transport.stop();
}

/// The smallest terminal: header, the cursor's row, the way to saved
/// versions and the keys all on the screen, and no age column; a wide one
/// has the ages.
#[test]
fn the_card_fits_the_smallest_terminal() {
    let mut app = app_with_steps(6);
    open_history(&mut app);
    press_shift(&mut app, 'G');
    let small = screen(&app, 60, 16);
    assert!(small.contains("history \u{00b7} 6 steps"), "no header:\n{small}");
    assert!(small.contains("\u{25B6} the song as opened"), "the cursor's row is off the card:\n{small}");
    assert!(small.contains("spc+u: saved versions"), "no door to the versions:\n{small}");
    assert!(small.contains("enter go there"), "no keys:\n{small}");
    assert!(!small.contains("<10 s"), "an age column on a narrow terminal:\n{small}");
    assert!(small.contains("-- HISTORY --"), "no mode tag:\n{small}");

    press(&mut app, KeyCode::Char('g'));
    let wide = screen(&app, 100, 30);
    assert!(wide.contains("\u{25CF} now  <10 s"), "no ages on a wide terminal:\n{wide}");
    for (w, h) in [(20, 6), (1, 1), (0, 0)] {
        let _ = screen(&app, w, h);
    }
}
