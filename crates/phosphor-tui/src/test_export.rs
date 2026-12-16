//! Export, played the way a player plays it: Space+B, the panel's keys,
//! the questions it asks, and the file it leaves.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::export::{ExportSettings, Format};
    use phosphor_app::render::{self, Progress, Song, Span};
    use phosphor_app::state::export_panel::{Phase, Row};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, screen};

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-export-ui-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A synth playing `bars` bars of a chord, exporting into `dir`.
    fn song_app(dir: &std::path::Path, bars: i64) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.export_dir = Some(dir.to_path_buf());
        app.create_instrument_track(InstrumentType::Synth);
        let notes = vec![NoteSnapshot { note: 60, velocity: 100, start_tick: 0, duration_ticks: 1920, muted: false }];
        let track = app.nav.tracks.iter_mut().find(|t| t.instrument_type.is_some()).unwrap();
        track.clips = (0..bars).map(|bar| Clip::of_notes(bar * 3840, 3840, notes.clone())).collect();
        app.resync_track_clips_to_audio(0, 0);
        app
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    /// Wait for the render the panel started, as the main loop would.
    fn wait_for_export(app: &mut App) {
        for _ in 0..2000 {
            app.poll_export();
            if app.export_job.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the export never finished");
    }

    fn walk_to(app: &mut App, row: Row) {
        for _ in 0..10 {
            press(app, KeyCode::Char('k'));
        }
        for _ in 0..10 {
            if app.nav.export.row() == row {
                return;
            }
            press(app, KeyCode::Char('j'));
        }
        panic!("no {row:?} row");
    }

    /// Space+B opens on ▶ export with the song's own settings, and says so
    /// in the mode tag; Esc closes it.
    #[test]
    fn the_panel_opens_on_export_with_the_songs_settings() {
        let dir = scratch("open");
        let mut source = song_app(&dir, 1);
        source.nav.export.settings = ExportSettings { format: Format::Mp3, mp3_kbps: 192, ..ExportSettings::default() };
        let path = dir.join("jam.phos");
        assert!(source.do_save(&path.display().to_string()));

        let mut app = song_app(&dir, 1);
        app.do_load(&path.display().to_string());
        space(&mut app, 'b');
        assert!(app.nav.export.open, "Space+B did not open the panel");
        assert_eq!(app.nav.export.row(), Row::Export);
        assert_eq!(app.nav.export.settings.format, Format::Mp3);
        assert_eq!(app.nav.export.settings.mp3_kbps, 192);
        assert_eq!(app.nav.export.target(), dir.join("jam.mp3"));
        let text = screen(&app, 100, 30);
        assert!(text.contains("-- EXPORT --"), "no mode tag:\n{text}");
        assert!(text.contains("192 kbps") && text.contains("\u{25b6} export"), "the rows are not drawn:\n{text}");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.export.open);
    }

    /// The smallest terminal draws the panel whole.
    #[test]
    fn the_panel_fits_the_smallest_terminal() {
        let dir = scratch("small");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        let text = screen(&app, 60, 16);
        assert!(text.contains("\u{25b6} export") && text.contains("format"), "{text}");
    }

    /// Enter writes the file, and the file is the render, sample for sample;
    /// the result card says where it went.
    #[test]
    fn an_export_writes_the_render() {
        let dir = scratch("write");
        let mut app = song_app(&dir, 2);
        space(&mut app, 'b');
        walk_to(&mut app, Row::Format);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.export.settings.format, Format::WavFloat);
        walk_to(&mut app, Row::Export);
        let expected_song = Song { tracks: app.nav.tracks.clone(), tempo_bpm: app.engine.transport.tempo_bpm() };
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.export.phase, Phase::Running(_)), "Enter did not start the export");
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card") };
        let file = report.paths[0].clone();
        assert_eq!(file.parent(), Some(dir.as_path()));
        assert!(file.file_name().unwrap().to_string_lossy().starts_with("untitled "));
        let text = screen(&app, 100, 30);
        assert!(text.contains("exported") && text.contains("LUFS"), "no result card:\n{text}");

        let mut rendered = Vec::new();
        let span = Span { start: 0, end: 2 * 3840, tail: true };
        render::render(&expected_song, span, 44_100, 1, &Progress::default(), |b| {
            rendered.extend_from_slice(b);
            Ok(())
        })
        .unwrap();
        let written: Vec<f32> = hound::WavReader::open(&file).unwrap().samples::<f32>().map(Result::unwrap).collect();
        assert_eq!(written.len(), rendered.len());
        assert!(written.iter().zip(&rendered).all(|(a, b)| a.to_bits() == b.to_bits()), "the file is not the render");
        // Not on the undo stack: it changed nothing in the song.
        assert!(!app.nav.undo_stack.can_undo());
    }

    /// A file already there is asked about; n keeps it, and the panel.
    #[test]
    fn overwriting_asks_first() {
        let dir = scratch("overwrite");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        let target = app.nav.export.target();
        std::fs::write(&target, b"last week's mix").unwrap();
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "it wrote over a file without asking");
        assert!(app.nav.confirm_modal.message.starts_with("Overwrite untitled "));
        press(&mut app, KeyCode::Char('n'));
        assert!(app.export_job.is_none());
        assert!(app.nav.export.open, "no closed the panel");
        assert_eq!(std::fs::read(&target).unwrap(), b"last week's mix");

        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        wait_for_export(&mut app);
        assert_ne!(std::fs::read(&target).unwrap(), b"last week's mix");
    }

    /// Esc while rendering stops it at once and writes nothing: the file
    /// that was there is left alone, and no `.part` is left beside it.
    #[test]
    fn cancel_writes_nothing() {
        let dir = scratch("cancel");
        let mut app = song_app(&dir, 200);
        space(&mut app, 'b');
        let target = app.nav.export.target();
        std::fs::write(&target, b"last week's mix").unwrap();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert!(matches!(app.nav.export.phase, Phase::Running(_)));
        press(&mut app, KeyCode::Esc);
        assert!(app.export_job.is_none(), "the render is still running");
        assert!(matches!(app.nav.export.phase, Phase::Settings));
        assert_eq!(app.live_status(), Some("export cancelled \u{00b7} nothing written"));
        assert_eq!(std::fs::read(&target).unwrap(), b"last week's mix");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a .part was left behind");
    }

    /// Muted or soloed tracks play as they are, and the panel says so.
    #[test]
    fn the_panel_warns_about_mutes_and_solos() {
        let dir = scratch("warn");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        assert!(!screen(&app, 100, 30).contains("muted"));
        press(&mut app, KeyCode::Esc);
        app.nav.tracks.iter_mut().find(|t| t.instrument_type.is_some()).unwrap().muted = true;
        space(&mut app, 'b');
        let text = screen(&app, 100, 30);
        assert!(text.contains("1 muted \u{00b7} the file plays them as they are"), "{text}");
    }

    /// Missing sounds are asked about before anything is rendered.
    #[test]
    fn missing_sounds_are_asked_about() {
        let dir = scratch("missing");
        let mut source = song_app(&dir, 1);
        source.create_instrument_track(InstrumentType::Sampler);
        let wav = dir.join("gone.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::create(&wav, spec).unwrap();
        for i in 0..4410 {
            writer.write_sample(((i % 100) * 100) as i16).unwrap();
        }
        writer.finalize().unwrap();
        source.nav.focused_pane = Pane::ClipView;
        source.do_load_sample(&wav.display().to_string());
        let path = dir.join("song.phos");
        assert!(source.do_save(&path.display().to_string()));
        std::fs::remove_file(&wav).unwrap();

        let mut app = song_app(&dir, 1);
        app.do_load(&path.display().to_string());
        space(&mut app, 'b');
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "it exported past a missing sound without asking");
        assert_eq!(app.nav.confirm_modal.message, "1 sound is missing \u{2014} export anyway?  y/n");
        press(&mut app, KeyCode::Char('n'));
        assert!(app.export_job.is_none());
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        wait_for_export(&mut app);
        assert!(dir.join("song.wav").exists());
    }

    /// No export while recording: the transport is the player's.
    #[test]
    fn no_export_while_recording() {
        let dir = scratch("recording");
        let mut app = song_app(&dir, 1);
        app.engine.transport.toggle_record();
        space(&mut app, 'b');
        press(&mut app, KeyCode::Enter);
        assert!(app.export_job.is_none());
        assert!(app.live_status().is_some_and(|s| s.starts_with("stop recording first")));
    }

    /// `to`: the save list in the export folder, and the name chosen there
    /// is the file the export writes.
    #[test]
    fn to_chooses_the_folder_and_the_name() {
        let dir = scratch("to");
        let elsewhere = dir.join("mixes");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        walk_to(&mut app, Row::To);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.file_picker.open);
        assert!(matches!(app.nav.file_picker.purpose, PickerPurpose::ExportAudio(Format::Wav24)));
        // Into `mixes`, then a name.
        press(&mut app, KeyCode::Backspace); // the suggested name goes whole
        while app.nav.file_picker.selected().is_some_and(|e| e.name != "mixes") {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.file_picker.dir, elsewhere);
        for ch in "final".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        assert_eq!(app.nav.file_picker.name_suffix(), ".wav");
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.file_picker.open);
        assert!(app.nav.export.open, "the panel did not come back");
        assert_eq!(app.nav.export.target(), elsewhere.join("final.wav"));
        assert_eq!(app.export_dir.as_deref(), Some(elsewhere.as_path()));
    }
}
