//! MIDI files, played the way a player plays them: Space+I and the list it
//! opens, the one undo step an import is, Space+O on a `.mid`, and the
//! export panel's `midi` format.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::render::Span;
    use phosphor_app::state::PickerPurpose;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::project::TrackKind;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl};

    const BAR: i64 = 3840;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-midi-ui-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(dir: &std::path::Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.browse_sessions = Some(dir.to_path_buf());
        app.export_dir = Some(dir.to_path_buf());
        app
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    fn note(start: i64) -> NoteSnapshot {
        NoteSnapshot::new(60, 100, start, 480)
    }

    /// A two-part file at 96 BPM in 3/4: a piano and a drum kit.
    fn write_song(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let part = |name: &str, instrument: InstrumentType| {
            let mut track = TrackState::new(name, 0, false, TrackKind::Instrument, vec![Clip::of_notes(0, BAR, vec![note(0), note(960)])]);
            track.instrument_type = Some(instrument);
            track.synth_params = phosphor_app::preset::defaults(instrument);
            track
        };
        let mut tracks = vec![part("piano", InstrumentType::DX7), part("drums", InstrumentType::DrumRack)];
        tracks.extend(initial_tracks());
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 9_600, ramp: false }],
            vec![MeterPoint { tick: 0, sig: Signature { num: 3, den: 4 } }],
        );
        let (bytes, _) = phosphor_app::midi_file::export::song_to_midi(&tracks, &map, &phosphor_core::chord_map::ChordMap::EMPTY, Span { start: 0, end: BAR, tail: true }, name);
        let path = dir.join(format!("{name}.mid"));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn instruments(app: &App) -> Vec<String> {
        app.nav.tracks.iter().filter(|t| t.instrument_type.is_some()).map(|t| t.name.clone()).collect()
    }

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default()
    }

    /// Space+I lists the MIDI files and nothing else; Enter imports one
    /// into a song with music in it, which keeps its own tempo and says
    /// what the file's was. One `u` takes the whole import back; Ctrl+R
    /// brings it back with sound.
    #[test]
    fn space_i_imports_a_file_as_one_undo_step() {
        let dir = scratch("import");
        write_song(&dir, "tune");
        std::fs::write(dir.join("kick.wav"), b"RIFF").unwrap();
        std::fs::write(dir.join("jam.phos"), b"{}").unwrap();
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[0].clips = vec![Clip::of_notes(0, BAR, vec![note(0)])];
        app.resync_track_clips_to_audio(0, 0);
        let before = instruments(&app);

        space(&mut app, 'i');
        assert!(app.nav.file_picker.open);
        assert_eq!(app.nav.file_picker.purpose, PickerPurpose::Import);
        let files: Vec<&str> = app.nav.file_picker.entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
        // An audio file imports too, as a clip; a project does not.
        assert_eq!(files, vec!["kick.wav", "tune.mid"]);
        app.nav.file_picker.focus_named("tune.mid");
        press(&mut app, KeyCode::Enter);

        assert!(!app.nav.file_picker.open);
        assert_eq!(instruments(&app), vec!["synth", "piano", "drums"]);
        assert_eq!(app.nav.tempo.base_centibpm(), 12_000, "a song with music keeps its tempo");
        assert_eq!(status(&app), "2 tracks at bar 1 \u{00b7} kept 120 bpm (file: 96)");
        let drums = &app.nav.tracks[2];
        assert_eq!(drums.instrument_type, Some(InstrumentType::DrumRack));
        assert!(drums.mixer_id.is_some() && drums.handle.is_some(), "the import plays");

        press(&mut app, KeyCode::Char('u'));
        assert_eq!(instruments(&app), before, "one undo takes the whole import back");
        assert_eq!(status(&app), "undo: import midi");
        press_ctrl(&mut app, 'r');
        assert_eq!(instruments(&app), vec!["synth", "piano", "drums"]);
        assert!(app.nav.tracks[1..3].iter().all(|t| t.handle.is_some() && t.clips[0].notes.len() == 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Into an empty song the file brings its tempo and signature, and the
    /// undo takes them back with the tracks.
    #[test]
    fn an_empty_song_takes_the_files_tempo_and_gives_it_back_on_undo() {
        let dir = scratch("empty");
        let path = write_song(&dir, "tune");
        let mut app = app_in(&dir);
        app.do_import_midi(&path.display().to_string());
        assert_eq!(instruments(&app), vec!["piano", "drums"]);
        assert_eq!(app.nav.tempo.base_centibpm(), 9_600);
        assert_eq!(app.nav.tempo.signature_at(0), Signature { num: 3, den: 4 });
        assert_eq!(app.engine.transport.tempo_bpm().round(), 96.0, "the engine follows");
        press(&mut app, KeyCode::Char('u'));
        assert!(instruments(&app).is_empty());
        assert_eq!(*app.nav.tempo, TempoMap::default());
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tempo.base_centibpm(), 9_600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The typed road behind the picker reaches the same import; a file
    /// that is not MIDI is a sentence, not a change.
    #[test]
    fn a_typed_path_imports_and_a_bad_file_says_why() {
        let dir = scratch("typed");
        let path = write_song(&dir, "tune");
        let bad = dir.join("fake.mid");
        std::fs::write(&bad, b"not midi at all").unwrap();
        let mut app = app_in(&dir);
        space(&mut app, 'i');
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(app.nav.input_modal.kind, InputModalKind::ImportPath);
        for _ in 0..400 {
            press(&mut app, KeyCode::Backspace);
        }
        crate::test_support::type_line(&mut app, &bad.display().to_string());
        press(&mut app, KeyCode::Enter);
        assert!(instruments(&app).is_empty());
        assert!(status(&app).starts_with("fake.mid: not a MIDI file"), "{}", status(&app));
        app.do_import_midi(&path.display().to_string());
        assert_eq!(instruments(&app).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Space+O lists MIDI files beside the projects, and one opens as a new
    /// song with no project file: Ctrl+S offers the file's name, and the
    /// `.mid` is never written over. Nothing from the old song survives —
    /// history, loop brace, click — and since it had unsaved changes, the
    /// open asked first; `n` would have kept it.
    #[test]
    fn space_o_opens_a_midi_file_as_an_untitled_song() {
        let dir = scratch("open");
        let path = write_song(&dir, "tune");
        std::fs::write(dir.join("jam.phos"), b"{}").unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut app = app_in(&dir);
        app.create_instrument_track_undoable(InstrumentType::Juno60);
        app.session_path = Some(dir.join("old.phos"));

        space(&mut app, 'o');
        let mut files: Vec<&str> = app.nav.file_picker.entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
        files.sort_unstable();
        assert_eq!(files, vec!["jam.phos", "tune.mid"]);
        app.nav.loop_editor.set_region(8 * BAR, 9 * BAR);
        app.nav.loop_editor.enabled = true;
        app.nav.file_picker.focus_named("tune.mid");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "unsaved changes were about to go without a word");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(instruments(&app), vec!["juno"], "no kept the song");
        space(&mut app, 'o');
        app.nav.file_picker.focus_named("tune.mid");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));

        assert_eq!(instruments(&app), vec!["piano", "drums"]);
        assert_eq!(app.session_path, None);
        assert_eq!(app.nav.tempo.base_centibpm(), 9_600);
        assert!(!app.nav.loop_editor.enabled && app.nav.loop_editor.start == 0, "the old song's brace came along");
        assert_eq!(status(&app), "opened tune.mid \u{00b7} 2 tracks \u{00b7} ctrl+s names it");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(instruments(&app), vec!["piano", "drums"], "a new song has no history to undo");

        press(&mut app, KeyCode::Esc);
        press_ctrl(&mut app, 's');
        assert!(app.nav.file_picker.open);
        assert_eq!(app.nav.file_picker.purpose, PickerPurpose::SaveSession);
        assert_eq!(app.nav.file_picker.name, "tune", "the save offers the file's name");
        assert_eq!(std::fs::read(&path).unwrap(), original, "the .mid is untouched");
        press(&mut app, KeyCode::Esc);
        space(&mut app, 'b');
        assert_eq!(app.nav.export.target().file_stem().unwrap(), "tune", "the export goes by the file's name too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Space+B, format `midi`: the rate row goes (a MIDI file has no
    /// sound to sample), the file is written whole under its own name with
    /// no `.part` left, and the result card counts tracks and notes rather
    /// than peak and loudness. Exporting again asks before writing over it.
    #[test]
    fn the_export_panel_writes_a_midi_file() {
        use phosphor_app::export::Format;
        use phosphor_app::state::export_panel::{Phase, Row};
        let dir = scratch("export");
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[0].clips = vec![Clip::of_notes(0, BAR, vec![note(0), note(960)])];
        app.resync_track_clips_to_audio(0, 0);
        app.nav.export.settings.name = Some("tune".into());

        space(&mut app, 'b');
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('k'));
        }
        // Past `what` and `files`.
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.export.row(), Row::Format);
        for _ in 0..8 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.export.settings.format, Format::Midi);
        assert_eq!(app.nav.export.rows(), &[Row::What, Row::Format, Row::To, Row::Export]);
        let text = crate::test_support::screen(&app, 80, 24);
        assert!(text.contains("midi \u{00b7} type 1") && !text.contains("rate"), "{text}");
        assert_eq!(app.nav.export.target(), dir.join("tune.mid"));
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('j'));
        }
        press(&mut app, KeyCode::Enter);
        for _ in 0..400 {
            app.poll_export();
            if app.export_job.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let Phase::Done(report) = &app.nav.export.phase else { panic!("no result: {}", status(&app)) };
        assert_eq!(report.lines()[1], "0:02 \u{00b7} 1 track \u{00b7} 2 notes");
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["tune.mid"], "nothing but the file");
        let back = phosphor_app::midi_file::read::read(&std::fs::read(dir.join("tune.mid")).unwrap()).unwrap();
        assert_eq!(back.note_count(), 2);
        assert_eq!(back.parts[0].name.as_deref(), Some("synth"));

        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.nav.export.phase, Phase::Settings));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "no question before writing over tune.mid");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `phosphor --export song.phos out.mid` writes the same file with no
    /// screen, and says what it wrote.
    #[test]
    fn the_headless_export_writes_midi_from_the_name() {
        use phosphor_app::export::headless::{export, Request};
        let dir = scratch("headless");
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.tracks[0].clips = vec![Clip::of_notes(0, BAR, vec![note(0), note(960)])];
        let session = dir.join("jam.phos");
        assert!(app.do_save(&session.display().to_string()));
        let out = dir.join("jam.mid");
        let mut said = Vec::new();
        let request = Request { session: &session, out: &out, brace: false, rate: None };
        let progress = std::sync::Arc::new(phosphor_app::render::Progress::default());
        assert!(export(&request, &progress, |line| said.push(line.to_string()), None).is_ok());
        assert_eq!(said[0], format!("exporting {}", out.display()));
        assert_eq!(said.last().unwrap(), "0:02 \u{00b7} 1 track \u{00b7} 2 notes");
        let back = phosphor_app::midi_file::read::read(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(back.note_count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file with nothing to import costs the open song nothing.
    #[test]
    fn opening_an_empty_midi_file_leaves_the_song_alone() {
        let dir = scratch("nothing");
        let path = dir.join("empty.mid");
        let (bytes, _) = phosphor_app::midi_file::export::song_to_midi(&initial_tracks(), &TempoMap::default(), &phosphor_core::chord_map::ChordMap::EMPTY, Span { start: 0, end: BAR, tail: true }, "e");
        std::fs::write(&path, bytes).unwrap();
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        app.session_path = Some(dir.join("keep.phos"));
        app.do_load(&path.display().to_string());
        assert_eq!(instruments(&app), vec!["synth"]);
        assert_eq!(app.session_path, Some(dir.join("keep.phos")));
        assert_eq!(status(&app), "the MIDI file has no notes in it \u{00b7} nothing imported");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
