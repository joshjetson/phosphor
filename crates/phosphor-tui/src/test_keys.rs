//! What arrives at `handle_event`, and what it is allowed to act on.
//!
//! A Unix terminal reports a keystroke once, as a press. The Windows console
//! reports the key going down *and* coming back up, and crossterm hands both
//! to us as `KeyEventKind::Press` and `KeyEventKind::Release` — one physical
//! keystroke, two trips through every action in `handle_event`.
//!
//! The existing suites do not catch this: `test_presets` and `test_fader` both
//! build their events with `kind: KeyEventKind::Press` spelled out, so they
//! describe a Unix terminal and pass whether or not the release is filtered.
//! Everything here sends the pair a Windows console would send.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use crate::app::App;
    use crate::state::Pane;
    use phosphor_core::EngineConfig;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn send(app: &mut App, code: KeyCode, kind: KeyEventKind) {
        app.handle_event(Event::Key(KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind,
            state: KeyEventState::NONE,
        }));
    }

    /// One physical keystroke as a Windows console reports it.
    fn keystroke(app: &mut App, code: KeyCode) {
        send(app, code, KeyEventKind::Press);
        send(app, code, KeyEventKind::Release);
    }

    /// The symptom that would make the application look broken rather than
    /// lossy: a toggle flipped by the press and flipped straight back by the
    /// release, so the control reads as dead.
    #[test]
    fn a_toggle_flips_once_per_keystroke() {
        let mut app = app();
        assert!(!app.nav.space_menu.open, "the menu starts closed");

        keystroke(&mut app, KeyCode::Char(' '));
        assert!(app.nav.space_menu.open, "Space opened the menu and the key release closed it again");

        keystroke(&mut app, KeyCode::Char(' '));
        assert!(!app.nav.space_menu.open, "the second keystroke did not close the menu");
    }

    /// A cursor that moves two rows per press is the same defect on a control
    /// where it is merely wrong rather than invisible.
    #[test]
    fn a_cursor_moves_one_step_per_keystroke() {
        let mut app = app();
        assert_eq!(app.nav.focused_pane, Pane::Tracks);
        assert!(app.nav.tracks.len() >= 3, "this test needs rows to move between");
        assert_eq!(app.nav.track_cursor, 0);

        keystroke(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.track_cursor, 1, "one keystroke moved the cursor more than one row");

        keystroke(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.track_cursor, 2);
    }

    /// A release on its own changes nothing at all.
    #[test]
    fn a_release_on_its_own_does_nothing() {
        let mut app = app();
        send(&mut app, KeyCode::Char('j'), KeyEventKind::Release);
        assert_eq!(app.nav.track_cursor, 0, "a key coming back up moved the cursor");

        send(&mut app, KeyCode::Char(' '), KeyEventKind::Release);
        assert!(!app.nav.space_menu.open, "a key coming back up opened the menu");
    }

    /// A held key is how a knob gets swept, so a repeat is a press.
    ///
    /// Nothing produces `Repeat` as this application is built — crossterm
    /// reports it only for the kitty keyboard protocol, which needs
    /// `PushKeyboardEnhancementFlags` and this never sends it — so this pins
    /// the intent rather than a live path. It is the assertion that stops the
    /// release filter from being written as "only `Press`" and quietly
    /// breaking held keys the day the protocol is turned on.
    #[test]
    fn a_repeat_counts_as_a_press() {
        let mut app = app();
        send(&mut app, KeyCode::Char('j'), KeyEventKind::Press);
        send(&mut app, KeyCode::Char('j'), KeyEventKind::Repeat);
        assert_eq!(app.nav.track_cursor, 2, "a held key stopped moving the cursor");
    }

    /// Quitting is one of the actions a doubled keystroke would run twice, and
    /// the one where the second run happens after the state it read is gone.
    #[test]
    fn ctrl_c_quits_on_the_press_and_not_again_on_the_release() {
        let mut app = app();
        assert!(app.running);
        app.handle_event(Event::Key(KeyEvent {
            code: KeyCode::Char('c'),
            modifiers: KeyModifiers::CONTROL,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        }));
        assert!(app.running, "the key coming back up quit the application");
    }

    /// Quitting a song with changes since it was saved asks first: `n`
    /// stays, `y` goes, and a second Ctrl+C at the question is a yes. A
    /// song with nothing to lose is asked too, now that Ctrl+C copies.
    #[test]
    fn quitting_over_unsaved_changes_asks_first() {
        use crate::state::ConfirmKind;
        use crate::test_support::{press, press_ctrl};
        let mut app = app();
        press_ctrl(&mut app, 'c');
        assert!(app.running && app.nav.confirm_modal.kind == ConfirmKind::Quit, "Ctrl+C quit without asking");
        press_ctrl(&mut app, 'c');
        assert!(!app.running, "a second Ctrl+C at the question did not quit");

        let mut app = self::app();
        app.create_instrument_track(crate::state::InstrumentType::Synth);
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char('m'));
        assert!(app.nav.undo_stack.is_changed());
        press_ctrl(&mut app, 'c');
        assert!(app.running, "unsaved work was thrown away without asking");
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::QuitOverChanges);
        press(&mut app, KeyCode::Char('n'));
        assert!(app.running && !app.nav.confirm_modal.open, "n did not keep the song open");
        press(&mut app, KeyCode::Char('q'));
        assert!(app.running && app.nav.confirm_modal.open, "q did not ask too");
        press(&mut app, KeyCode::Char('y'));
        assert!(!app.running, "y did not quit");

        let mut app = self::app();
        app.create_instrument_track(crate::state::InstrumentType::Synth);
        app.nav.focus_pane(Pane::Tracks);
        press(&mut app, KeyCode::Char('m'));
        press_ctrl(&mut app, 'c');
        press_ctrl(&mut app, 'c');
        assert!(!app.running, "a second Ctrl+C at the question did not quit");
    }

    /// A return's clip view is its rack: Space+3 there opens the effects on
    /// it — the reverb that ships on A — with the keys, and Tab walks the
    /// rack and the return's own page and nothing a return has not got.
    /// (It used to have no clip view at all, and its effects could be added
    /// but never seen again.)
    #[test]
    fn a_return_opens_onto_its_rack() {
        use crate::test_support::press;
        let mut app = app();
        let bus = app.nav.tracks.iter().position(crate::state::TrackState::is_bus).expect("no bus");
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = bus;
        app.nav.show_current_track_controls();
        assert!(app.nav.clip_view_visible && app.nav.strip_view());
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('3'));
        assert_eq!(app.nav.focused_pane, Pane::ClipView, "the keys did not go to the return's rack");
        assert_eq!(app.nav.clip_view.fx_panel_tab, crate::state::FxPanelTab::TrackFx);
        assert_eq!(app.nav.rack_slot_at(0), Some(crate::state::RackSlot::Audio(0)), "the reverb is not in the rack");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.nav.clip_view.clip_tab, crate::state::ClipTab::Strip);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.nav.clip_view.focus, crate::state::ClipViewFocus::FxPanel, "Tab left the return's two places");
        assert_eq!(app.nav.clip_view.fx_panel_tab, crate::state::FxPanelTab::TrackFx, "a return grew a synth tab");
    }

    /// The tracks pane walks only the rows it draws: on the smallest screen
    /// the cursor's track stays on it, and a tall screen shows more than five.
    #[test]
    fn the_cursor_track_stays_on_a_small_screen() {
        use crate::test_support::press;
        let mut app = app();
        for _ in 0..6 {
            app.create_instrument_track(crate::state::InstrumentType::Synth);
        }
        app.nav.clip_view_visible = false;
        assert!(crate::ui::track_rows(&app.nav, 60) > 5, "a tall screen still shows five tracks");
        app.nav.clip_view_visible = true;
        app.nav.track_rows = crate::ui::track_rows(&app.nav, 16);
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = 0;
        app.nav.track_scroll = 0;
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('j'));
            assert!(app.nav.shown_rows().contains(&app.nav.track_cursor), "the cursor's track scrolled out of view");
        }
        let shown = crate::test_support::screen(&app, 60, 16);
        let name = app.nav.tracks[app.nav.track_cursor].name.clone();
        assert!(shown.contains(&name), "{name} is not on the screen:\n{shown}");
    }

    /// The pane scrolled down to the cursor while the clip view shared the
    /// screen; Esc closes the clip view, and the rows that were scrolled
    /// off the top come back into the room it leaves — the first track was
    /// left off the screen beside twenty empty rows.
    #[test]
    fn closing_the_clip_view_brings_the_scrolled_off_tracks_back() {
        use crate::test_support::press;
        let (w, h) = (100, 30);
        let mut app = app();
        // Four, the returns and the master: all of them fit the pane the
        // clip view leaves, and not the half it shares.
        for _ in 0..4 {
            app.create_instrument_track(crate::state::InstrumentType::Synth);
        }
        app.nav.focus_pane(Pane::Tracks);
        app.follow_layout(w, h);
        press(&mut app, KeyCode::Enter);
        app.follow_layout(w, h);
        assert!(app.nav.clip_view_visible, "Enter did not open the clip view");
        press(&mut app, KeyCode::Esc);
        for _ in 0..10 {
            press(&mut app, KeyCode::Char('j'));
            app.follow_layout(w, h);
        }
        press(&mut app, KeyCode::Enter);
        app.follow_layout(w, h);
        assert!(app.nav.track_scroll > 0, "the pane never scrolled, so this proves nothing");
        press(&mut app, KeyCode::Esc);
        app.follow_layout(w, h);
        assert!(!app.nav.clip_view_visible);
        assert_eq!(app.nav.track_scroll, 0, "the first tracks stayed scrolled off an emptied pane");
        let shown = crate::test_support::screen(&app, w, h);
        assert!(shown.contains(&app.nav.tracks[0].name), "track 1 is not on the screen:\n{shown}");
    }

    /// A folded group's rows put away while the cursor was on one of them:
    /// the cursor comes up to the group's row rather than sitting on a row
    /// nobody can see.
    #[test]
    fn a_cursor_left_on_a_folded_away_row_comes_to_its_group() {
        let mut app = app();
        for _ in 0..3 {
            app.create_instrument_track(crate::state::InstrumentType::Synth);
        }
        app.nav.focus_pane(Pane::Tracks);
        app.group_selection();
        let group = app.nav.tracks.iter().position(crate::state::TrackState::is_group).expect("a group");
        app.nav.tracks[group].folded = true;
        app.nav.track_cursor = app.nav.tracks.iter().position(|t| t.group.is_some()).unwrap();
        app.after_input();
        assert!(!app.nav.is_folded_away(app.nav.track_cursor), "the cursor sits on a hidden row");
        assert!(app.nav.shown_rows().contains(&app.nav.track_cursor));
    }
}
