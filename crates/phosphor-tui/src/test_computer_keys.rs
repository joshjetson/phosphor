//! The computer keyboard as a MIDI keyboard, through the real keys: Ctrl+K
//! in, letters as notes, and the notes reaching what a controller's reach.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A synth track, selected so the keys reach it, and the mode on.
    fn playing(releases: bool) -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.show_current_track_controls();
        app.key_releases = Some(releases);
        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on);
        app
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    fn release(app: &mut App, ch: char) {
        app.handle_event(Event::Key(KeyEvent {
            code: KeyCode::Char(ch),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        }));
    }

    fn notes(app: &App, track: usize) -> Vec<u8> {
        let mut out: Vec<u8> =
            app.nav.tracks[track].clips.iter().flat_map(|c| c.notes.iter().map(|n| n.note)).collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn ctrl_k_says_where_the_keys_are_and_esc_leaves() {
        let mut app = playing(true);
        assert_eq!(status(&app), "C4 \u{00b7} vel 100 \u{00b7} chords and holds work");
        assert!(screen(&app, 120, 32).contains("-- KEYS --"));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.computer_keys.on);
        assert_eq!(status(&app), "keys off");

        let mut app = playing(false);
        assert_eq!(status(&app), "C4 \u{00b7} vel 100 \u{00b7} one note at a time here");
        press_ctrl(&mut app, 'k');
        assert!(!app.nav.computer_keys.on, "Ctrl+K again leaves");
    }

    /// The letters belong to the mode: `q` does not quit, `d` does not
    /// delete, an unmapped letter does nothing at all.
    #[test]
    fn no_letter_falls_through_to_the_panes() {
        let mut app = playing(false);
        let tracks = app.nav.tracks.len();
        type_line(&mut app, "qdmsi1");
        press_shift(&mut app, 'D');
        assert!(app.running, "q quit");
        assert!(!app.nav.confirm_modal.open, "d asked to delete");
        assert_eq!(app.nav.tracks.len(), tracks);
        assert!(!app.nav.tracks[app.nav.track_cursor].muted, "m muted");
        assert!(app.nav.computer_keys.on);
    }

    #[test]
    fn backspace_undoes_because_u_is_a_note() {
        let mut app = playing(false);
        app.nav.toggle_mute();
        let track = app.nav.track_cursor;
        assert!(app.nav.tracks[track].muted);
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[track].muted, "u played a note");
        press(&mut app, KeyCode::Backspace);
        assert!(!app.nav.tracks[track].muted, "Backspace undid the mute");
    }

    /// A chord played on the letters is kept by Space+K exactly as a
    /// controller's is: the notes went through the same tap.
    #[test]
    fn a_chord_is_kept_like_a_controller_s() {
        let mut app = playing(true);
        let track = app.nav.track_cursor;
        type_line(&mut app, "adg");
        for ch in "adg".chars() {
            release(&mut app, ch);
        }
        let now = phosphor_midi::clock::now_micros();
        assert!(app.nav.capture.waiting(now, |_| true).is_some(), "the keep cell should light");
        press(&mut app, KeyCode::Char(' '));
        press_shift(&mut app, 'K');
        assert_eq!(notes(&app, track), [60, 64, 67], "{}", status(&app));
        assert!(app.nav.computer_keys.on, "keeping does not leave the mode");
    }

    #[test]
    fn leaving_lets_go_of_every_note() {
        let mut app = playing(true);
        type_line(&mut app, "ag");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.computer_keys.held.release_all().is_empty(), "a note was left sounding");
        // ...and so does Space, which opens the menu over the mode.
        press_ctrl(&mut app, 'k');
        type_line(&mut app, "a");
        press(&mut app, KeyCode::Char(' '));
        assert!(app.nav.space_menu.open);
        assert!(app.nav.computer_keys.held.release_all().is_empty());
        assert!(app.nav.computer_keys.on, "the mode is back when the menu closes");
    }

    #[test]
    fn octave_and_velocity_say_what_they_did() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(status(&app), "octave C5 (a = C5)");
        for _ in 0..9 {
            press(&mut app, KeyCode::Char('z'));
        }
        assert_eq!(status(&app), "lowest octave");
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(status(&app), "velocity 80");
    }

    #[test]
    fn learn_refuses_a_taken_key_and_esc_keeps_the_old_map() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(status(&app), "tap your C key \u{00b7} 1 of 18");
        assert!(screen(&app, 120, 32).contains(" -- KEYMAP -- "));
        press(&mut app, KeyCode::Char('q'));
        assert_eq!(status(&app), "tap your C# key \u{00b7} 2 of 18");
        press(&mut app, KeyCode::Char('q'));
        assert_eq!(status(&app), "that key is taken \u{00b7} tap the next one");
        press(&mut app, KeyCode::Backspace);
        assert_eq!(status(&app), "tap your C key \u{00b7} 1 of 18");
        press(&mut app, KeyCode::Esc);
        assert_eq!(status(&app), "learn cancelled \u{00b7} old keys kept");
        assert!(app.nav.computer_keys.on, "Esc left the learn, not the mode");
        assert_eq!(app.nav.computer_keys.note_of('a'), Some(60));
    }

    #[test]
    fn the_practice_room_refuses_it() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Esc);
        app.nav.practice.open = true;
        press_ctrl(&mut app, 'k');
        assert!(!app.nav.computer_keys.on);
        assert_eq!(status(&app), "fingers needs a MIDI keyboard");
    }

    #[test]
    fn a_track_with_nothing_to_play_says_so() {
        let mut app = app();
        // A send bus under the cursor and selected.
        app.nav.track_cursor = app.nav.tracks.iter().position(|t| t.is_bus()).unwrap();
        app.nav.show_current_track_controls();
        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on);
        assert_eq!(status(&app), "keys play an instrument track \u{00b7} pick one");
        app.status_message = None;
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(status(&app), "keys play an instrument track \u{00b7} pick one");
    }

    /// The Space menu has a row for it, and Ctrl+K works with the menu open.
    #[test]
    fn the_space_menu_reaches_it() {
        let mut app = app();
        press(&mut app, KeyCode::Char(' '));
        let row = SPACE_ACTIONS.iter().position(|(key, ..)| *key == KEYS_ROW).unwrap();
        app.nav.space_menu.cursor = row;
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.computer_keys.on);
        assert!(!app.nav.space_menu.open);
        press(&mut app, KeyCode::Esc);

        press(&mut app, KeyCode::Char(' '));
        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on);
        assert!(!app.nav.space_menu.open);
    }

    /// A Space menu action that opens something leaves the mode; play
    /// does not.
    #[test]
    fn space_play_keeps_the_mode_and_space_t_leaves_it() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('p'));
        assert!(app.engine.transport.is_playing());
        assert!(app.nav.computer_keys.on);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('t'));
        assert!(app.nav.ruler.open);
        assert!(!app.nav.computer_keys.on);
    }

    /// The hint bar fits at sixty columns with the way out on it.
    #[test]
    fn the_hints_fit_the_smallest_terminal() {
        let mut app = playing(false);
        app.status_message = None;
        let bar = screen(&app, 60, 16).lines().last().unwrap().to_string();
        assert!(bar.contains("-- KEYS --"), "{bar}");
        for hint in ["a\u{2013}'\u{00b7}mono", "esc\u{00b7}out", "zx\u{00b7}C4", "cv\u{00b7}vel 100", "\u{232b}\u{00b7}undo"] {
            assert!(bar.contains(hint), "{hint} missing from {bar}");
        }
    }
}
