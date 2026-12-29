//! A wavetable synth's own tables, as a player brings them in: `i` and the
//! picker's answer, the frame-size question, the table reaching the engine,
//! one undo, `x` keeping it, the song carrying it, and a missing one in red.
//!
//! The library is the test build's own folder (the `test-home` feature),
//! never the player's; each test holds the home while it writes there and
//! looks back, as the what's-new card's tests redirect it.

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crossterm::event::KeyCode;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::wavetable::panel::{osc, osc_param};

    use crate::app::App;
    use crate::state::*;
    use crate::test_mouse::frame;
    use crate::test_mouse_controls::panel_app;
    use crate::test_support::press;
    use crate::test_whats_new::tests::hold_test_home;

    /// A scratch folder of the test's own, under the system's temporary
    /// folder, gone when the test is.
    fn scratch(tag: &str) -> phosphor_app::paths::ScratchDir {
        phosphor_app::paths::ScratchDir::new(&format!("phosphor-wt-tables-{tag}"))
    }

    /// A table file of `frames` frames of `frame` points, ramps; with the
    /// clm chunk when `chunk`.
    fn table_file(path: &Path, frames: usize, frame: usize, chunk: bool) {
        let points: Vec<f32> = (0..frames * frame).map(|i| ((i % frame) as f32 / frame as f32) * 2.0 - 1.0).collect();
        let mut bytes = phosphor_app::wavetable::files::riff::write(&points, frame, true);
        if !chunk {
            let at = bytes.windows(4).position(|w| w == b"clm ").unwrap();
            let len = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            bytes.drain(at..at + 8 + len + (len & 1));
            let riff = (bytes.len() - 8) as u32;
            bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// The panel on oscillator A's first page, drawn, the engine's commands
    /// so far taken.
    fn on_osc_a() -> App {
        let mut app = panel_app(InstrumentType::Wavetable);
        app.nav.clip_view.synth_param_cursor = osc_param(0, osc::POS);
        app.after_input();
        frame(&mut app);
        app.drain_mixer_commands();
        app
    }

    fn tables_sent(app: &App) -> Vec<(usize, String)> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetWavetable { osc, table, .. } => Some((osc, table.name().to_string())),
                _ => None,
            })
            .collect()
    }

    fn reading(app: &App) -> Option<(String, bool)> {
        app.nav.user_table_reading(0)
    }

    /// The import of `path` begun and waited for, polled as the main loop
    /// polls it once a frame.
    fn import(app: &mut App, path: &Path) {
        app.import_table_file(path);
        finish(app);
    }

    fn finish(app: &mut App) {
        while app.table_importing() {
            std::thread::yield_now();
            app.poll_table_import();
        }
        app.after_input();
    }

    /// `i` opens the picker for oscillator A; a file with its chunk comes
    /// straight on, reads USER:, reaches the engine, and one undo takes it.
    #[test]
    fn a_table_file_comes_on_and_undoes() {
        let _home = hold_test_home();
        let dir = scratch("import");
        let path = dir.join("ramps.wav");
        table_file(&path, 4, 1024, true);
        let mut app = on_osc_a();
        press(&mut app, KeyCode::Char('i'));
        assert!(app.nav.file_picker.open, "i did not open the picker");
        assert_eq!(app.nav.file_picker.purpose, phosphor_app::state::PickerPurpose::ImportTable(0));
        app.nav.file_picker.close();
        app.import_table_file(&path);
        assert!(app.status_message.as_ref().unwrap().0.contains("importing ramps"), "no progress line");
        finish(&mut app);
        assert_eq!(reading(&app), Some(("USER:ramps".into(), false)));
        assert_eq!(tables_sent(&app), vec![(0, "ramps".to_string())], "the engine never got the table");
        assert!(app.status_message.as_ref().unwrap().0.contains("4 frames"));
        app.perform_undo();
        app.after_input();
        assert_eq!(reading(&app), None, "the undo kept the table");
        assert!(!tables_sent(&app).is_empty(), "the engine was not given the factory table back");
    }

    /// A file that does not say its frame size asks; the answer cuts it;
    /// a turn of the knob goes back to the factory list.
    #[test]
    fn a_file_that_does_not_say_asks() {
        let _home = hold_test_home();
        let dir = scratch("ask");
        let path = dir.join("loose.wav");
        table_file(&path, 5, 1200, false);
        let mut app = on_osc_a();
        import(&mut app, &path);
        assert!(app.nav.input_modal.open, "the frame size was not asked");
        for c in "1200".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.input_modal.open, "the answer left the question open");
        finish(&mut app);
        assert_eq!(reading(&app).map(|r| r.0), Some("USER:loose".into()));
        let table = app.nav.tracks[app.nav.track_cursor].user_tables[0].clone().unwrap();
        assert_eq!(table.table().unwrap().frames(), 5);
        app.nav.clip_view.synth_param_cursor = osc_param(0, osc::TABLE);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(reading(&app), None, "a turned knob kept the user table");
    }

    /// The song keeps its table beside it and plays it on reopening; a song
    /// naming a table found nowhere keeps it in its place, missing.
    #[test]
    fn the_song_carries_its_table() {
        let _home = hold_test_home();
        let dir = scratch("song");
        let path = dir.join("ramps.wav");
        table_file(&path, 2, 2048, true);
        let mut app = on_osc_a();
        import(&mut app, &path);
        let song = dir.join("song.phos");
        assert!(app.do_save(song.to_str().unwrap()));
        let beside: Vec<_> = std::fs::read_dir(dir.join("song.samples")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(beside.iter().any(|n| n.to_string_lossy().starts_with("wavetable-ramps-")), "no table beside the song: {beside:?}");
        let mut opened = crate::test_mouse::app();
        opened.do_load(song.to_str().unwrap());
        let track = opened.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Wavetable)).unwrap();
        assert!(track.user_tables[0].as_ref().is_some_and(|t| t.found.is_some()), "the song lost its table");
        // A song naming a table by an id no file builds: found nowhere.
        let text = std::fs::read_to_string(&song).unwrap();
        let mut file: phosphor_app::session::SessionFile = serde_json::from_str(&text).unwrap();
        let named = file.tracks.iter_mut().find(|t| !t.user_tables.is_empty()).unwrap();
        named.user_tables[0].id ^= 1;
        let lost_song = dir.join("lost.phos");
        std::fs::write(&lost_song, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let mut lost = crate::test_mouse::app();
        lost.do_load(lost_song.to_str().unwrap());
        let track = lost.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Wavetable)).unwrap();
        let missing = track.user_tables[0].as_ref().expect("a missing table lost its place");
        assert!(missing.found.is_none(), "a table no file builds was found");
        assert_eq!(missing.name, "ramps");
        // Red in the narrow column at the smallest size, as on the panel.
        lost.nav.track_cursor = lost.nav.tracks.iter().position(|t| t.instrument_type == Some(InstrumentType::Wavetable)).unwrap();
        lost.nav.clip_view.synth_param_cursor = osc_param(0, osc::TABLE);
        lost.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        lost.nav.clip_view.focus = ClipViewFocus::FxPanel;
        lost.nav.clip_view.fx_panel_tab = FxPanelTab::Synth;
        let backend = ratatui::backend::TestBackend::new(60, 16);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        let snapshot = lost.engine.transport.snapshot();
        terminal.draw(|frame| crate::ui::render(frame, &snapshot, &lost.nav, None)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let red = crate::ui::missing_style().fg;
        let row = (0..16u16).find(|&y| (0..60u16).map(|x| buffer[(x, y)].symbol()).collect::<String>().contains("USER:ramps"));
        let row = row.expect("the missing table's reading is not in the narrow column");
        let line: String = (0..60u16).map(|x| buffer[(x, row)].symbol()).collect();
        let at = line.find("USER").unwrap();
        let x = line[..at].chars().count() as u16;
        assert_eq!(buffer[(x, row)].fg, red.unwrap(), "the missing table does not read red in the narrow column");
    }

    /// A new patch drops the oscillator's own table — it was the old
    /// patch's — and one undo brings the old patch back with its table.
    #[test]
    fn a_new_patch_drops_the_table_and_undo_brings_both() {
        let _home = hold_test_home();
        let dir = scratch("patch");
        let path = dir.join("ramps.wav");
        table_file(&path, 2, 2048, true);
        let mut app = on_osc_a();
        import(&mut app, &path);
        assert!(reading(&app).is_some());
        app.nav.clip_view.synth_param_cursor = phosphor_dsp::wavetable::panel::P_PATCH;
        let patch_before = app.nav.tracks[app.nav.track_cursor].synth_params[phosphor_dsp::wavetable::panel::P_PATCH];
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(reading(&app), None, "the new patch kept the old one's table");
        app.perform_undo();
        app.after_input();
        let track = &app.nav.tracks[app.nav.track_cursor];
        assert_eq!(track.synth_params[phosphor_dsp::wavetable::panel::P_PATCH], patch_before, "the undo left the new patch");
        assert_eq!(reading(&app).map(|r| r.0), Some("USER:ramps".into()), "the undo did not bring the table back");
    }

    /// `w` asks the name, the table's own offered, and writes oscillator
    /// A's table to the library under the name typed.
    #[test]
    fn w_writes_the_table_under_a_name() {
        let _home = hold_test_home();
        let mut app = on_osc_a();
        press(&mut app, KeyCode::Char('w'));
        assert!(app.nav.input_modal.open, "w asked no name");
        assert_eq!(app.nav.input_modal.placeholder(), "Basic Shapes", "the table's own name was not offered");
        app.nav.input_modal.buffer = "my shapes".into();
        press(&mut app, KeyCode::Enter);
        let words = app.status_message.as_ref().unwrap().0.clone();
        assert!(words.contains("my shapes written to your wavetables"), "{words}");
        let dir = phosphor_app::wavetable::files::library::dir().unwrap();
        assert!(dir.join("my shapes.wav").is_file(), "nothing written under the name");
    }

    /// Esc while a long table imports stops it: the oscillator keeps what
    /// it had, and the words say so.
    #[test]
    fn esc_stops_an_import() {
        let _home = hold_test_home();
        let dir = scratch("stop");
        let path = dir.join("long.wav");
        table_file(&path, 256, 2048, true);
        let mut app = on_osc_a();
        app.import_table_file(&path);
        press(&mut app, KeyCode::Esc);
        finish(&mut app);
        assert_eq!(reading(&app), None, "a stopped import put its table on");
        let words = app.status_message.as_ref().unwrap().0.clone();
        assert!(words.contains("long not imported"), "{words}");
    }
}
