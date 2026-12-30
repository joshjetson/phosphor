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
        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on);
        // A test has no terminal to ask: as if it had answered.
        app.nav.computer_keys.releases = releases;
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
        let mut app = playing(false);
        assert_eq!(status(&app), "C4 \u{00b7} vel 100 \u{00b7} one note at a time here");
        assert!(screen(&app, 120, 32).contains("-- KEYS --"));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.computer_keys.on);
        assert_eq!(status(&app), "keys off");
        press_ctrl(&mut app, 'k');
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
        assert!(app.nav.computer_keys.release_all().is_empty(), "the u's note was let go first");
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
        assert!(app.nav.computer_keys.release_all().is_empty(), "a note was left sounding");
        // ...and so does Space, which opens the menu over the mode.
        press_ctrl(&mut app, 'k');
        type_line(&mut app, "a");
        press(&mut app, KeyCode::Char(' '));
        assert!(app.nav.space_menu.open);
        assert!(app.nav.computer_keys.release_all().is_empty());
        assert!(app.nav.computer_keys.on, "the mode is back when the menu closes");
    }

    #[test]
    fn octave_and_velocity_say_what_they_did() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(status(&app), "octave C5");
        for _ in 0..9 {
            press(&mut app, KeyCode::Char('z'));
        }
        assert_eq!(status(&app), "octave C-1");
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(status(&app), "velocity 80");
    }

    #[test]
    fn learn_refuses_a_taken_key_and_esc_keeps_the_old_map() {
        let mut app = playing(false);
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(status(&app), "tap your C4 key \u{00b7} 1 of 22");
        assert!(screen(&app, 120, 32).contains(" -- KEYMAP -- "));
        press(&mut app, KeyCode::Char('q'));
        assert_eq!(status(&app), "tap your C#4 key \u{00b7} 2 of 22");
        press(&mut app, KeyCode::Char('q'));
        assert_eq!(status(&app), "that key is taken \u{00b7} tap the next one");
        press(&mut app, KeyCode::Backspace);
        assert_eq!(status(&app), "tap your C4 key \u{00b7} 1 of 22");
        press(&mut app, KeyCode::Esc);
        assert_eq!(status(&app), "learn cancelled \u{00b7} old keys kept");
        assert!(app.nav.computer_keys.on, "Esc left the learn, not the mode");
        assert_eq!(app.nav.computer_keys.note_of('a'), Some(60));
    }

    /// Colemak has r where QWERTY has s: it plays D, the key in r's place
    /// (p) starts the learn, and the hints name the keys as printed.
    #[test]
    fn a_followed_layout_plays_r_and_moves_the_learn() {
        let mut app = playing(true);
        let typed: Vec<_> = "awrfstgdjhlneyi;o'zxcvp".chars().map(Some).collect();
        app.nav.computer_keys.follow(&typed);
        press(&mut app, KeyCode::Char('r'));
        assert!(app.nav.computer_keys.learning.is_none(), "r started a learn");
        assert_eq!(app.nav.computer_keys.release_all().len(), 1, "r played nothing");
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(status(&app), "tap your C4 key \u{00b7} 1 of 22");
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

    fn key(app: &mut App, code: KeyCode, kind: KeyEventKind) {
        app.handle_event(Event::Key(KeyEvent { code, modifiers: KeyModifiers::NONE, kind, state: KeyEventState::NONE }));
    }

    /// The window losing focus lets go of the notes, and the letters stay
    /// notes: leaving the mode would make them commands again.
    #[test]
    fn losing_focus_ends_the_notes_not_the_mode() {
        let mut app = playing(true);
        type_line(&mut app, "a");
        app.handle_event(Event::FocusLost);
        assert!(app.nav.computer_keys.on);
        assert!(app.nav.computer_keys.release_all().is_empty());
    }

    /// A key-up that arrives with a question over the mode still ends its
    /// note.
    #[test]
    fn a_key_up_under_a_question_ends_its_note() {
        let mut app = playing(true);
        type_line(&mut app, "a");
        press_ctrl(&mut app, 'c');
        assert!(app.nav.confirm_modal.open || !app.running);
        release(&mut app, 'a');
        assert!(app.nav.computer_keys.release_all().is_empty(), "the a is still sounding");
    }

    /// A held note key's repeats are swallowed; a held tempo key's are not.
    #[test]
    fn only_a_note_key_s_repeats_are_swallowed() {
        let mut app = playing(true);
        let bpm = app.engine.transport.tempo_bpm();
        key(&mut app, KeyCode::Char('+'), KeyEventKind::Press);
        key(&mut app, KeyCode::Char('+'), KeyEventKind::Repeat);
        assert!(app.engine.transport.tempo_bpm() >= bpm + 2.0, "the held + stopped at one");
        key(&mut app, KeyCode::Char('a'), KeyEventKind::Press);
        key(&mut app, KeyCode::Char('a'), KeyEventKind::Repeat);
        key(&mut app, KeyCode::Char('+'), KeyEventKind::Release);
        assert_eq!(app.nav.computer_keys.release_all().len(), 1, "the + coming up ended the a");
    }

    #[test]
    fn a_capital_asks_about_caps_lock() {
        let mut app = playing(false);
        press_shift(&mut app, 'A');
        assert_eq!(status(&app), "caps lock on? the keys are small letters");
    }

    /// A bass and a chords track, both armed, the cursor on the bass in the
    /// tracks pane with nothing selected; `bass_armed` false disarms the
    /// bass with its `r`.
    fn bass_and_chords(bass_armed: bool) -> (App, usize, usize) {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let bass = app.nav.track_cursor;
        app.create_instrument_track(InstrumentType::Synth);
        let chords = app.nav.track_cursor;
        app.nav.tracks[bass].name = "bass".to_string();
        app.nav.tracks[chords].name = "chords".to_string();
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = false;
        for track in [chords, bass] {
            app.nav.track_cursor = track;
            if !app.nav.tracks[track].armed {
                press(&mut app, KeyCode::Char('r'));
            }
        }
        if !bass_armed {
            press(&mut app, KeyCode::Char('r'));
        }
        assert_eq!(app.nav.tracks[bass].armed, bass_armed);
        assert!(app.nav.tracks[chords].armed);
        (app, bass, chords)
    }

    /// Enter on the bass, the cursor moved to the chords to look at them,
    /// Space+r: the take is the bass's — the track Enter chose — and the
    /// bar says so. It used to go to the chords because they were armed
    /// and under the cursor.
    #[test]
    fn the_selected_track_records_wherever_the_cursor_looks() {
        let (mut app, bass, chords) = bass_and_chords(true);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.track_cursor, chords, "j did not reach the chords");
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('r'));
        assert!(app.engine.transport.is_recording());
        assert!(app.nav.tracks[bass].is_midi_target(), "the take left the selected bass");
        assert!(!app.nav.tracks[chords].is_midi_target(), "the chords under the cursor took the keys");
        let said = status(&app);
        assert_eq!(said, "rec on \u{00b7} records bass");
        assert!(said.chars().count() <= 44);
    }

    /// The selected track can't record — the bass disarmed — so the armed
    /// track under the cursor takes it, and nothing needs saying. This used
    /// to record nothing, without a word.
    #[test]
    fn an_armed_track_under_the_cursor_records_when_the_selected_one_cannot() {
        let (mut app, bass, chords) = bass_and_chords(false);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('r'));
        assert!(app.nav.tracks[chords].is_midi_target(), "the armed chords under the cursor do not hear the keys");
        assert!(!app.nav.tracks[bass].is_midi_target());
        let said = status(&app);
        assert!(!said.contains("records") && !said.contains("no track will record"), "{said}");
    }

    /// Thrown with nothing armed, the record switch says no take will land.
    #[test]
    fn the_record_switch_with_nothing_armed_says_so_in_sixty_columns() {
        let mut app = playing(true);
        for track in &mut app.nav.tracks {
            track.armed = false;
            track.sync_to_audio();
        }
        app.toggle_record_switch();
        let said = status(&app);
        assert_eq!(said, "rec on \u{00b7} no track will record \u{00b7} r arms the one here");
        assert!(said.chars().count() <= 60);
    }
}
