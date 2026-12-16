//! The song's sections, driven through the real App with the real keys:
//! named on the ruler, braced, moved with their music, copied, stamped,
//! jumped to, the song's end marked — and what reaches the engine, the
//! screen, an export and the session file.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{Clip, InstrumentType};
    use crate::test_support::{press, press_shift, screen, type_line};

    const BAR: i64 = Transport::PPQ * 4;

    fn note(pitch: u8, start_tick: i64) -> NoteSnapshot {
        NoteSnapshot { note: pitch, velocity: 100, start_tick, duration_ticks: 240, muted: false }
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    fn sections(app: &App) -> Vec<(i64, String)> {
        app.nav.tempo.sections().iter().map(|p| (p.tick, p.name.to_string())).collect()
    }

    /// A synth track with one note at the top of each of bars 1-6.
    fn song() -> (App, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.create_instrument_track(InstrumentType::Synth);
        let t = app.nav.track_cursor;
        let notes = (0..6).map(|b| note(60 + b as u8, b * BAR)).collect();
        app.nav.tracks[t].clips.push(Clip::of_notes(0, 6 * BAR, notes));
        app.nav.tracks[t].clips[0].number = 1;
        (app, t)
    }

    fn pitches(app: &App, t: usize) -> Vec<(i64, u8)> {
        let mut out: Vec<(i64, u8)> = app.nav.tracks[t]
            .clips
            .iter()
            .flat_map(|c| c.notes.iter().map(move |n| (c.start_tick + n.start_tick, n.note)))
            .collect();
        out.sort_unstable();
        out
    }

    /// Space+T, up to the sections row, and `a` with a name at each of the
    /// given bars (counted from one).
    fn name_parts(app: &mut App, parts: &[(i64, &str)]) {
        space(app, 't');
        press(app, KeyCode::Char('k'));
        assert_eq!(app.nav.ruler.row, crate::state::ruler::RulerRow::Section, "k did not reach the sections row");
        for &(bar, name) in parts {
            app.nav.ruler.cursor = (bar - 1) * BAR;
            press(app, KeyCode::Char('a'));
            assert!(app.nav.input_modal.open, "a did not ask for a name");
            type_line(app, name);
            press(app, KeyCode::Enter);
        }
    }

    /// The journey: two sections named, shown on the strip, the lanes'
    /// ruler and the top bar; J moves the first after the second with its
    /// notes; u puts it back; Ctrl+R moves it again.
    #[test]
    fn sections_are_named_shown_moved_and_undone() {
        let (mut app, t) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        assert_eq!(sections(&app), vec![(0, "intro".into()), (2 * BAR, "verse".into())]);
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("sections") && shown.contains("intro") && shown.contains("verse"), "{shown}");

        // `a` on a boundary says to rename instead; the field's suggestion
        // is the next usual name.
        app.nav.ruler.cursor = 0;
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(status(&app), "a section starts here \u{00b7} n renames it");
        app.nav.ruler.cursor = 4 * BAR;
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.nav.input_modal.placeholder(), "chorus");
        press(&mut app, KeyCode::Esc);

        // J on the intro: the verse's four bars come first.
        app.nav.ruler.cursor = BAR;
        press_shift(&mut app, 'J');
        assert_eq!(sections(&app), vec![(0, "verse".into()), (4 * BAR, "intro".into())]);
        assert_eq!(app.nav.ruler.cursor, 4 * BAR, "the cursor did not go with the section");
        assert_eq!(pitches(&app, t), vec![(0, 62), (BAR, 63), (2 * BAR, 64), (3 * BAR, 65), (4 * BAR, 60), (5 * BAR, 61)]);
        assert!(status(&app).starts_with("intro (bars 5-6)"), "{}", status(&app));

        press(&mut app, KeyCode::Char('u'));
        assert_eq!(sections(&app)[0], (0, "intro".into()), "one u did not put the sections back");
        assert_eq!(pitches(&app, t)[0], (0, 60), "one u did not put the notes back");
        crate::test_support::press_ctrl(&mut app, 'r');
        assert_eq!(pitches(&app, t)[0], (0, 62), "redo did not move it again");

        // The top bar names the section under the playhead.
        press(&mut app, KeyCode::Esc);
        app.engine.transport.set_position(5 * BAR);
        let top = screen(&app, 140, 30);
        assert!(top.lines().next().unwrap_or_default().contains("intro"), "{top}");
    }

    /// n renames, d asks and deletes, and both undo.
    #[test]
    fn sections_rename_and_delete() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        app.nav.ruler.cursor = 3 * BAR;
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.ruler.cursor, 2 * BAR, "n did not go to the section's first bar");
        type_line(&mut app, "chorus");
        press(&mut app, KeyCode::Enter);
        assert_eq!(sections(&app)[1], (2 * BAR, "chorus".into()));

        press(&mut app, KeyCode::Char('d'));
        assert!(app.nav.confirm_modal.open, "d did not ask");
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(sections(&app), vec![(0, "intro".into())]);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(sections(&app).len(), 2);
    }

    /// Enter braces the section and turns the loop on — so the loop
    /// editor's y/x/p work on it.
    #[test]
    fn enter_makes_the_section_the_brace() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        app.nav.ruler.cursor = 3 * BAR;
        press(&mut app, KeyCode::Enter);
        let le = &app.nav.loop_editor;
        assert!(le.enabled && app.engine.transport.is_looping());
        assert_eq!((le.start, le.end), (2 * BAR, 6 * BAR), "the brace is not the verse");
        assert!(status(&app).starts_with("brace on verse (bars 3-6)"), "{}", status(&app));
    }

    /// y copies a section with its music; p stamps it at the cursor,
    /// asking first because there is music there; one u takes it back.
    #[test]
    fn a_section_copies_and_stamps() {
        let (mut app, t) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        app.nav.ruler.cursor = 0;
        press(&mut app, KeyCode::Char('y'));
        assert!(status(&app).starts_with("intro copied"), "{}", status(&app));
        app.nav.ruler.cursor = 4 * BAR;
        press(&mut app, KeyCode::Char('p'));
        assert!(app.nav.confirm_modal.open, "p over music did not ask");
        assert!(app.nav.confirm_modal.message.contains("bars 5-6"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(pitches(&app, t)[4..], [(4 * BAR, 60), (5 * BAR, 61)]);
        assert_eq!(sections(&app)[2], (4 * BAR, "intro".into()));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(pitches(&app, t)[4..], [(4 * BAR, 64), (5 * BAR, 65)], "one u did not take the stamp back");
        assert_eq!(sections(&app).len(), 2);
    }

    /// ' and a digit: at once when stopped; at the next bar line while
    /// playing, shown in the top bar, Esc letting it go.
    #[test]
    fn a_jump_waits_for_the_bar_line_and_esc_cancels_it() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        press(&mut app, KeyCode::Esc);

        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.engine.transport.position_ticks(), 2 * BAR, "stopped, the jump should be at once");

        app.engine.transport.set_position(BAR / 2);
        app.engine.transport.play();
        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.engine.transport.pending_jump(), Some((BAR, 2 * BAR)), "not queued for the next bar");
        assert_eq!(app.engine.transport.position_ticks(), BAR / 2, "it jumped before the bar line");
        let top = screen(&app, 140, 30);
        assert!(top.lines().next().unwrap_or_default().contains("\u{2192} verse at bar 2"), "{top}");

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.engine.transport.pending_jump(), None, "Esc did not cancel the jump");

        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('7'));
        assert!(status(&app).starts_with("no section 7"), "{}", status(&app));
    }

    /// e marks the end: the whole-song brace and an export stop there,
    /// and the mark is saved with the song; an old song is unchanged.
    #[test]
    fn the_end_mark_is_where_the_song_stops_and_is_saved() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        app.nav.ruler.cursor = 4 * BAR;
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.nav.tempo.end(), Some(4 * BAR));
        assert!(screen(&app, 120, 30).contains("end"));
        assert_eq!(phosphor_app::timeline::arranged_end(&app.nav.tracks, &app.nav.tempo), Some(4 * BAR));
        let settings = phosphor_app::export::ExportSettings::default();
        let span = phosphor_app::export::Job::check(&app.nav.tracks, &app.nav.tempo, &settings, 44_100, (0, 0));
        assert_eq!(span.map(|s| s.end).ok(), Some(4 * BAR), "export did not stop at the end mark");

        let dir = std::env::temp_dir().join(format!("phosphor-sections-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parts.phos");
        assert!(app.do_save(&path.display().to_string()));
        let mut back = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        back.do_load(&path.display().to_string());
        assert_eq!(*back.nav.tempo, *app.nav.tempo, "sections and the end mark did not survive the round trip");

        let mut plain = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        let plain_path = dir.join("plain.phos");
        assert!(plain.do_save(&plain_path.display().to_string()));
        let json = std::fs::read_to_string(&plain_path).unwrap();
        assert!(!json.contains("tempo_map") && !json.contains("\"end_tick\""), "a song without sections wrote them");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The small terminal: the strip folds to one line and nothing falls
    /// over with sections on it.
    #[test]
    fn sections_fit_a_small_terminal() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("intro"), "{shown}");
    }

    /// While recording a section jump is refused: the take would land in
    /// the wrong bars.
    #[test]
    fn a_jump_is_refused_while_recording() {
        let (mut app, _) = song();
        name_parts(&mut app, &[(1, "intro"), (3, "verse")]);
        press(&mut app, KeyCode::Esc);
        app.engine.transport.play();
        app.engine.transport.toggle_record();
        press(&mut app, KeyCode::Char('\''));
        press(&mut app, KeyCode::Char('2'));
        assert_eq!(app.engine.transport.pending_jump(), None);
        assert_eq!(status(&app), "stop recording to jump");
    }
}
