//! The main screen as the Glow look draws it: the two-row transport, the
//! headers that grow with the width, the piano roll's keys lighting, the
//! note inspector, and the Space menu's sheet and search — driven the way
//! the terminal drives them, at every size the screen supports.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use crate::state::{InstrumentType, TrackElement};
    use crate::test_chords::tests::{app_with, clip_of};
    use crate::test_support::{press, press_shift, screen};

    /// Every size, small, odd and large, with a clip open, the song
    /// playing and the menu up, draws without a panic.
    #[test]
    fn every_size_draws() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        clip_of(&mut app, ti, &[60, 64, 67, 72]);
        app.nav.open_clip_view(ti, 0);
        app.engine.transport.play();
        for (w, h) in [(60, 16), (61, 17), (79, 23), (99, 24), (100, 25), (139, 35), (140, 36), (149, 40), (150, 45), (160, 45), (200, 60), (301, 30)] {
            let _ = screen(&app, w, h);
        }
        press(&mut app, KeyCode::Char(' '));
        for (w, h) in [(60, 16), (100, 30), (160, 45), (200, 60)] {
            let _ = screen(&app, w, h);
        }
        press(&mut app, KeyCode::Char('/'));
        crate::test_support::type_line(&mut app, "lo");
        for (w, h) in [(60, 16), (100, 30), (160, 45), (200, 60)] {
            let _ = screen(&app, w, h);
        }
    }

    /// Tall, the transport takes two rows with the play state and the
    /// clock; short, one row with the position as text.
    #[test]
    fn the_transport_takes_two_rows_on_a_tall_screen() {
        let (app, _) = app_with(InstrumentType::Synth);
        let tall = screen(&app, 160, 45);
        let rows: Vec<&str> = tall.lines().collect();
        assert!(rows[0].contains("STOP") && rows[0].contains("bpm:120"), "{}", rows[0]);
        assert!(rows[1].contains("00:00.00"), "no clock on the second row: {}", rows[1]);
        assert!(rows[0].contains(" L ") || rows[0].contains("L "), "no master meter: {}", rows[0]);
        let short = screen(&app, 60, 16);
        assert!(short.lines().next().unwrap_or_default().contains("1.1.000"), "{short}");
    }

    /// With no device keeping time, the top bar says nothing can be heard
    /// — at the smallest size and on the two-row bar alike, beside the
    /// play state rather than in place of it.
    #[test]
    fn the_top_bar_says_when_nothing_can_be_heard() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        assert!(!screen(&app, 160, 45).contains("SILENT"), "silent with nothing wrong");
        app.nav.audio_silent = true;
        for (w, h) in [(60, 16), (100, 30), (160, 45)] {
            let shown = screen(&app, w, h);
            let top: String = shown.lines().take(2).collect();
            assert!(top.contains("\u{26A0}SILENT"), "no warning at {w}\u{d7}{h}:\n{shown}");
        }
        let tall = screen(&app, 160, 45);
        assert!(tall.lines().next().unwrap_or_default().contains("STOP"), "the play state gave way:\n{tall}");
    }

    /// The header grows with the width and keeps every cell: a narrow row
    /// has `fx` and the dB, a wide one the name and the patch as well.
    #[test]
    fn the_header_grows_and_keeps_its_cells() {
        let (app, ti) = app_with(InstrumentType::Juno60);
        let name = app.nav.tracks[ti].name.clone();
        let narrow = screen(&app, 80, 30);
        assert!(narrow.contains("fx") && narrow.contains(" -2"), "{narrow}");
        let wide = screen(&app, 160, 45);
        assert!(wide.contains(&name) && wide.contains("Juno-60 \u{00b7}"), "no name or patch on a wide header:\n{wide}");
        assert!(wide.contains("fx") && wide.contains(" -2"), "a wide header lost a cell:\n{wide}");
    }

    /// The fader's capitals stride six decibels and stop at unity on the
    /// way past it, and undo as the fader always has.
    #[test]
    fn the_fader_strides_and_stops_at_unity() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.nav.track_element = TrackElement::Volume;
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.element_locked, "Enter did not hold the fader");
        let db = |app: &crate::app::App| app.nav.tracks[ti].volume_db().map(f32::round);
        press_shift(&mut app, 'H');
        // A new track's fader reads -2: six below is -8.
        assert_eq!(db(&app), Some(-8.0), "a stride down is not six decibels");
        press_shift(&mut app, 'L');
        press_shift(&mut app, 'L');
        assert_eq!(db(&app), Some(0.0), "the stride did not stop at unity");
        press_shift(&mut app, 'L');
        assert_eq!(db(&app), Some(6.0));
        // The fader's moves coalesce into one gesture, strides and steps
        // alike: one u takes it back to where it started.
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(db(&app), Some(-2.0), "one u did not take the gesture back");
    }

    /// `/` in the menu searches; Enter runs what it found; Esc clears the
    /// text before it closes the menu.
    #[test]
    fn space_slash_searches_and_runs() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('/'));
        crate::test_support::type_line(&mut app, "loop");
        assert!(app.nav.space_menu.open, "a letter ran an action while searching");
        let shown = screen(&app, 160, 45);
        assert!(shown.contains("-- SEARCH --") && shown.contains("loop"), "{shown}");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.loop_editor.active, "Enter did not run the loop it found");
        assert!(!app.nav.space_menu.open);

        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.space_menu.open && app.nav.space_menu.search.as_deref() == Some(""), "Esc did not clear first");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.space_menu.open, "the second Esc did not close the menu");
    }

    /// Help found by the search opens the help topics, with the search put
    /// away rather than left running over them.
    #[test]
    fn searching_help_opens_the_topics() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('/'));
        crate::test_support::type_line(&mut app, "help");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.space_menu.open, "the menu closed");
        assert_eq!(app.nav.space_menu.section, crate::state::SpaceMenuSection::Help);
        assert!(app.nav.space_menu.search.is_none(), "the search stayed up over the topics");
    }

    /// The sheet shows every group and says the cursor's item in full.
    #[test]
    fn the_sheet_shows_every_group_and_spells_the_cursor_out() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        press(&mut app, KeyCode::Char(' '));
        let shown = screen(&app, 160, 45);
        for group in ["PLAY", "SONG", "EDIT", "GO TO", "SETUP"] {
            assert!(shown.contains(group), "no {group}:\n{shown}");
        }
        assert!(shown.contains("space p play/pause \u{2014} start or pause the song"), "{shown}");
        press(&mut app, KeyCode::Char(' '));
        assert!(app.engine.transport.is_playing(), "Space Space did not play");
    }

    /// The playhead never writes over a lane's name: on the smallest screen,
    /// where the name spans the first bars, the line passes behind it beat
    /// by beat and the name still reads whole.
    #[test]
    fn the_playhead_passes_behind_a_lane_s_name() {
        let (app, ti) = app_with(InstrumentType::Synth);
        // The name as the lane's floor writes it, a blank either side — which
        // also tells it from the `[synth]` tab.
        let floor = format!(" {} ", app.nav.tracks[ti].name.to_lowercase());
        app.engine.transport.play();
        let beat = phosphor_core::transport::Transport::PPQ;
        for at in (0..16 * beat).step_by(beat as usize / 2) {
            app.engine.transport.set_position(at);
            let shown = screen(&app, 60, 16);
            assert!(shown.contains(&floor), "the playhead at tick {at} broke `{floor}`:\n{shown}");
        }
    }
}
