//! Export, played the way a player plays it: Space+B, the panel's keys,
//! the questions it asks, the list behind `to`, and the files it leaves.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::export::{ExportSettings, Format, What};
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

    fn empty_app(dir: &std::path::Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.export_dir = Some(dir.to_path_buf());
        app
    }

    /// A synth playing `bars` bars of a note, exporting into `dir`.
    fn song_app(dir: &std::path::Path, bars: i64) -> App {
        let mut app = empty_app(dir);
        app.create_instrument_track(InstrumentType::Synth);
        let notes = vec![NoteSnapshot::new(60, 100, 0, 1920)];
        let track = app.nav.tracks.iter_mut().find(|t| t.instrument_type.is_some()).unwrap();
        track.clips = (0..bars).map(|bar| Clip::of_notes(bar * 3840, 3840, notes.clone())).collect();
        app.resync_track_clips_to_audio(0, 0);
        app
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            press(app, KeyCode::Char(ch));
        }
    }

    /// Wait for the render the panel started, as the main loop would.
    fn wait_for_export(app: &mut App) {
        for _ in 0..4000 {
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

    fn set_format(app: &mut App, format: Format) {
        walk_to(app, Row::Format);
        for _ in 0..8 {
            if app.nav.export.settings.format == format {
                break;
            }
            press(app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.export.settings.format, format);
        walk_to(app, Row::Export);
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
        app.status_message = None; // "opened: …" has the bar for now
        let text = screen(&app, 100, 30);
        assert!(text.contains("-- EXPORT --"), "no mode tag:\n{text}");
        assert!(text.contains("192 kbps") && text.contains("\u{25b6} export"), "the rows are not drawn:\n{text}");
        assert!(text.contains("j/k row \u{00b7} h/l change"), "no footer:\n{text}");
        assert!(text.contains("enter\u{00b7}export"), "the hint bar does not say what enter does:\n{text}");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.export.open);
    }

    /// Enter on a setting goes round; the hint names what Enter does on
    /// the row under the cursor.
    #[test]
    fn enter_on_a_setting_steps_it_round() {
        let dir = scratch("cycle");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        walk_to(&mut app, Row::What);
        assert!(screen(&app, 100, 30).contains("enter\u{00b7}change"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.export.settings.what, What::Brace);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.export.settings.what, What::Song, "enter did not go round");
        walk_to(&mut app, Row::To);
        let text = screen(&app, 100, 30);
        assert!(text.contains("enter\u{00b7}choose folder") && text.contains("\u{203a}"), "{text}");
    }

    /// The smallest terminal draws the panel, its progress and its result
    /// card whole.
    #[test]
    fn the_panel_fits_the_smallest_terminal() {
        let dir = scratch("small");
        let mut app = song_app(&dir, 64);
        space(&mut app, 'b');
        let text = screen(&app, 60, 16);
        assert!(text.contains("\u{25b6} export") && text.contains("format"), "{text}");
        press(&mut app, KeyCode::Enter);
        let text = screen(&app, 60, 16);
        assert!(text.contains("exporting") && text.contains("of"), "no progress at 60x16:\n{text}");
        wait_for_export(&mut app);
        let text = screen(&app, 60, 16);
        assert!(text.contains("exported") && text.contains("dBFS"), "no result card at 60x16:\n{text}");
    }

    /// Enter writes the file, and the file is the render, sample for sample;
    /// the result card says where it went, and Enter goes back to the rows,
    /// Esc closes.
    #[test]
    fn an_export_writes_the_render() {
        let dir = scratch("write");
        let mut app = song_app(&dir, 2);
        space(&mut app, 'b');
        set_format(&mut app, Format::WavFloat);
        let expected_song = Song::of(&app.nav);
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.export.phase, Phase::Running(_)), "Enter did not start the export");
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card") };
        let file = report.paths[0].clone();
        assert_eq!(file.parent(), Some(dir.as_path()));
        assert!(file.file_name().unwrap().to_string_lossy().starts_with("untitled "));
        let text = screen(&app, 100, 30);
        assert!(text.contains("exported") && text.contains("LUFS") && text.contains("\u{2212}"), "{text}");
        assert!(text.contains("enter back \u{00b7} esc close"), "{text}");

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

        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.export.phase, Phase::Settings), "enter did not go back to the rows");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.export.open);
    }

    /// `phosphor --export` renders at the rate the song was played at —
    /// the panel's "the song's" — so the two routes write the same file.
    /// A song saved before the rate was kept still renders at 48 kHz.
    #[test]
    fn the_headless_export_renders_at_the_songs_own_rate() {
        use phosphor_app::export::headless::{export, Request};
        let dir = scratch("headless-rate");
        let mut app = song_app(&dir, 1);
        let session = dir.join("jam.phos");
        assert!(app.do_save(&session.display().to_string()));
        let mut saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&session).unwrap()).unwrap();
        assert_eq!(saved["transport"]["sample_rate"], 44_100, "the song did not keep its rate");

        let headless = |out: &std::path::Path| {
            let request = Request { session: &session, out, brace: false, rate: None };
            assert!(export(&request, &std::sync::Arc::new(Progress::default()), |_| {}, None).is_ok());
            hound::WavReader::open(out).unwrap().spec().sample_rate
        };
        assert_eq!(headless(&dir.join("a.wav")), 44_100, "headless ignored the song's rate");

        // Without the field — every song saved before it existed — 48 kHz.
        saved["transport"].as_object_mut().unwrap().remove("sample_rate");
        std::fs::write(&session, saved.to_string()).unwrap();
        assert_eq!(headless(&dir.join("b.wav")), 48_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An empty song says so rather than writing silence.
    #[test]
    fn an_empty_song_says_so() {
        let dir = scratch("empty");
        let mut app = empty_app(&dir);
        space(&mut app, 'b');
        press(&mut app, KeyCode::Enter);
        assert!(app.export_job.is_none());
        assert_eq!(app.live_status(), Some("the song is empty \u{00b7} add a clip or a pattern first"));
    }

    /// The loop brace exports exactly the brace; an empty one says how to
    /// set it.
    #[test]
    fn the_loop_brace_exports_the_brace() {
        let dir = scratch("brace");
        let mut app = song_app(&dir, 4);
        app.nav.loop_editor.set_region(3840, 3 * 3840);
        space(&mut app, 'b');
        walk_to(&mut app, Row::What);
        press(&mut app, KeyCode::Char('l'));
        assert!(screen(&app, 100, 30).contains("loop brace \u{00b7} 2-3"));
        walk_to(&mut app, Row::Export);
        press(&mut app, KeyCode::Enter);
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card") };
        let frames = hound::WavReader::open(&report.paths[0]).unwrap().duration();
        assert_eq!(frames, 44_100 * 4, "two bars at 120 is four seconds, no tail");

        press(&mut app, KeyCode::Enter);
        // The editor never makes one this short; a session can carry one.
        app.nav.loop_editor.end = app.nav.loop_editor.start;
        press(&mut app, KeyCode::Esc);
        space(&mut app, 'b');
        assert!(screen(&app, 100, 30).contains("loop brace \u{00b7} not set (spc+l)"));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y')); // over the brace's first export
        assert!(app.export_job.is_none());
        assert_eq!(app.live_status(), Some("the loop brace is empty \u{00b7} set it with spc+l"));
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

    /// The MP3, and the pair: one question names both files, and both are
    /// written.
    #[test]
    fn mp3_and_the_pair_are_written_and_asked_about_together() {
        let dir = scratch("mp3");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        set_format(&mut app, Format::Mp3);
        press(&mut app, KeyCode::Enter);
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card") };
        let mp3 = report.paths[0].clone();
        assert_eq!(mp3.extension().unwrap(), "mp3");
        assert!(std::fs::read(&mp3).unwrap().starts_with(b"ID3"));

        press(&mut app, KeyCode::Enter);
        set_format(&mut app, Format::WavAndMp3);
        let wav = app.nav.export.target();
        std::fs::write(&wav, b"old").unwrap();
        press(&mut app, KeyCode::Enter);
        let wav_name = wav.file_name().unwrap().to_string_lossy().into_owned();
        let mp3_name = mp3.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(app.nav.confirm_modal.message, format!("Overwrite {wav_name} and {mp3_name}?  y/n"));
        press(&mut app, KeyCode::Char('y'));
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card") };
        assert_eq!(report.paths, vec![wav.clone(), mp3]);
        assert_ne!(std::fs::read(&wav).unwrap(), b"old");
    }

    /// Esc while rendering stops it without freezing the screen: it says
    /// "cancelling…", and the next poll says nothing was written — the file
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
        assert!(screen(&app, 100, 30).contains("cancelling\u{2026}"));
        wait_for_export(&mut app);
        assert!(matches!(app.nav.export.phase, Phase::Settings));
        assert_eq!(app.live_status(), Some("export cancelled \u{00b7} nothing written"));
        assert_eq!(std::fs::read(&target).unwrap(), b"last week's mix");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "a .part was left behind");
    }

    /// Quitting mid-export stops the render and leaves no `.part`.
    #[test]
    fn quitting_mid_export_leaves_nothing() {
        let dir = scratch("quit");
        let mut app = song_app(&dir, 200);
        space(&mut app, 'b');
        press(&mut app, KeyCode::Enter);
        assert!(app.export_job.is_some());
        app.abandon_export();
        assert!(app.export_job.is_none());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "the quit left a file behind");
    }

    /// Muted or soloed strips play as they are, and the panel says so.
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
        assert!(text.contains("1 track muted \u{00b7} the file sounds as you hear it now"), "{text}");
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
        assert_eq!(app.nav.confirm_modal.message, "1 sound is missing (drawn red) \u{2014} export with it silent?  y/n");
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
        assert_eq!(app.live_status(), Some("stop recording first (spc+r) \u{00b7} then export"));
    }

    /// `to`: the list opens on "export here as …"; Down to a folder and
    /// Enter walks into it with the name kept; Enter on "here" chooses.
    /// The name is saved with the song; the folder is remembered.
    #[test]
    fn to_chooses_the_folder_and_keeps_the_name() {
        let dir = scratch("to");
        let elsewhere = dir.join("mixes");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        walk_to(&mut app, Row::To);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.file_picker.open);
        assert!(matches!(app.nav.file_picker.purpose, PickerPurpose::Export(Format::Wav24)));
        assert!(app.nav.file_picker.on_here(), "it did not open on the here row");
        let text = screen(&app, 100, 30);
        assert!(text.contains("export here as untitled "), "{text}");
        assert!(text.contains("enter here / go in"), "{text}");

        press(&mut app, KeyCode::Down);
        assert_eq!(app.nav.file_picker.selected().unwrap().name, "mixes");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.file_picker.dir, elsewhere, "enter did not walk into the folder");
        assert!(app.nav.file_picker.name.starts_with("untitled "), "the name was lost on the way in");

        press(&mut app, KeyCode::Backspace);
        type_text(&mut app, "final");
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.file_picker.open);
        assert!(app.nav.export.open, "the panel did not come back");
        assert_eq!(app.nav.export.target(), elsewhere.join("final.wav"));
        assert_eq!(app.nav.export.settings.name.as_deref(), Some("final"));
        assert_eq!(app.export_dir.as_deref(), Some(elsewhere.as_path()));
    }

    /// A dot in a typed name is part of it, and a file's row lends its
    /// name and sends the cursor back to "here".
    #[test]
    fn a_dotted_name_survives_and_a_file_lends_its_name() {
        let dir = scratch("dotted");
        std::fs::write(dir.join("old take.wav"), b"x").unwrap();
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        walk_to(&mut app, Row::To);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.file_picker.name, "old take");
        assert!(app.nav.file_picker.on_here());
        assert!(!app.nav.file_picker.name_suggested, "a name taken on purpose reads as an offer");

        // Taken on purpose, so it edits like typing: a Backspace a letter.
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.nav.file_picker.name, "old tak");
        for _ in 0.."old tak".len() {
            press(&mut app, KeyCode::Backspace);
        }
        assert!(app.nav.file_picker.name.is_empty());
        type_text(&mut app, "mix v1.2");
        assert_eq!(app.nav.file_picker.name_suffix(), ".wav");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.export.target(), dir.join("mix v1.2.wav"));
    }

    /// Esc in the list goes back to the panel with nothing changed.
    #[test]
    fn esc_in_the_list_returns_to_the_panel() {
        let dir = scratch("esc");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        let before = app.nav.export.target();
        walk_to(&mut app, Row::To);
        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "zzz");
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.file_picker.open);
        assert!(app.nav.export.open);
        assert_eq!(app.nav.export.target(), before);
    }

    /// On a machine that has never exported, the export folder does not
    /// exist yet: the list makes it rather than saying it cannot read it.
    #[test]
    fn the_list_makes_the_export_folder() {
        let dir = scratch("fresh");
        let music = dir.join("Music").join("Phosphor");
        let mut app = song_app(&dir, 1);
        app.export_dir = Some(music.clone());
        space(&mut app, 'b');
        walk_to(&mut app, Row::To);
        press(&mut app, KeyCode::Enter);
        assert!(music.is_dir(), "the folder was not made");
        assert_eq!(app.nav.file_picker.dir, music);
        assert!(!app.nav.file_picker.unreadable);
    }

    /// A folder opened so its date can be set: Windows opens a folder only
    /// when asked to with the backup-semantics flag.
    fn open_folder(path: &std::path::Path) -> std::fs::File {
        let mut options = std::fs::File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            options.write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        }
        options.open(path).unwrap()
    }

    /// A stems export a crash cut short left `jam stems.part`: Space then
    /// small b sweeps it, and the next folder is `jam stems`, not
    /// `jam stems 2`. One written since this run began is left alone —
    /// another Phosphor may be writing it — and so is a folder named
    /// otherwise.
    #[test]
    fn a_crashed_stems_export_is_swept_when_the_panel_opens() {
        let dir = scratch("stale");
        let stale = dir.join("untitled stems.part");
        std::fs::create_dir_all(&stale).unwrap();
        let stem = stale.join("01 synth.wav.part");
        std::fs::write(&stem, b"half a stem").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&stem).unwrap().set_modified(old).unwrap();
        open_folder(&stale).set_modified(old).unwrap();
        let live = dir.join("other stems 2.part");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("01 a.wav.part"), b"being written").unwrap();
        let mine = dir.join("mine.part");
        std::fs::create_dir_all(&mine).unwrap();

        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        assert!(!stale.exists(), "the crashed export's .part folder was left");
        assert!(live.exists(), "a .part folder being written was swept");
        assert!(mine.exists(), "a folder that is not a stems .part was swept");
    }

    /// Stems, the way a player asks: `files` to stems, Enter. A folder of
    /// the track's file and the mix's, the card fitting the smallest
    /// screen; a second export makes a second folder rather than writing
    /// into the first.
    #[test]
    fn stems_go_into_a_folder_of_their_own() {
        let dir = scratch("stems");
        let mut app = song_app(&dir, 1);
        space(&mut app, 'b');
        walk_to(&mut app, Row::Files);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.export.settings.files, phosphor_app::export::Files::Stems);
        let text = screen(&app, 100, 30);
        assert!(text.contains("stems \u{00b7} 1 + Master.wav"), "{text}");
        assert!(text.contains("stems skip the master chain"), "{text}");
        walk_to(&mut app, Row::Export);
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.export.phase, Phase::Running(_)), "Enter did not start the stems");
        assert!(screen(&app, 60, 16).contains("exporting stems \u{00b7} 2 files"));
        wait_for_export(&mut app);
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result card: {:?}", app.status_message) };
        let folder = report.paths[0].clone();
        assert!(folder.file_name().unwrap().to_string_lossy().ends_with(" stems"), "{folder:?}");
        let mut names: Vec<String> =
            std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names.contains(&"Master.wav".to_string()) && names.iter().any(|n| n.starts_with("01 ")), "{names:?}");
        let text = screen(&app, 60, 16);
        assert!(text.contains("1 stem + Master.wav") && text.contains("Master.wav has it"), "no stems card at 60x16:\n{text}");

        press(&mut app, KeyCode::Enter);
        walk_to(&mut app, Row::Export);
        press(&mut app, KeyCode::Enter);
        wait_for_export(&mut app);
        let Phase::Done(again) = &app.nav.export.phase else { panic!("no second card") };
        assert_ne!(again.paths[0], folder, "the second export wrote into the first's folder");
        assert!(again.paths[0].to_string_lossy().ends_with(" stems 2"));
    }
}
