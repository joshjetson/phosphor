//! Importing an audio file, the way a player does it: Space+I or `I` and
//! the list, a file dropped on the window, the clip landing, one undo step,
//! saved and opened again — and a copy gone missing keeping its place.

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use crossterm::event::KeyCode;

    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift};

    const BAR: i64 = Transport::PPQ * 4;

    /// A folder of the test's own, gone when the test is.
    fn scratch(tag: &str) -> phosphor_app::paths::ScratchDir {
        phosphor_app::paths::ScratchDir::new(&format!("phosphor-import-ui-{tag}"))
    }

    /// An app browsing `dir`, its song named there — so the copies an
    /// import makes go into `dir` too, and leave with it, rather than into
    /// the run's scratch folder.
    fn app_in(dir: &Path) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44_100 }, false, false);
        app.browse_sessions = Some(dir.to_path_buf());
        app.set_session_path(Some(dir.join("song.phos")));
        app
    }

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default()
    }

    /// A click on every beat at `bpm` over a quiet tone, `beats` long, at
    /// `rate`: a drum loop, near enough.
    pub(crate) fn write_loop(path: &Path, rate: u32, channels: u16, bpm: f64, beats: f64) {
        let spec = hound::WavSpec { channels, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let beat = f64::from(rate) * 60.0 / bpm;
        for i in 0..(beat * beats) as usize {
            let into = i as f64 % beat;
            let s = if into < 200.0 { 0.8 } else { 0.1 * (i as f64 * 0.05).sin() };
            for _ in 0..channels {
                w.write_sample((s * 8_000_000.0) as i32).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    /// Wait for the import under way and land what it brought, as the
    /// frame loop does.
    pub(crate) fn finish_import(app: &mut App) {
        let started = std::time::Instant::now();
        while app.audio_importing() {
            assert!(started.elapsed().as_secs() < 120, "the import never finished");
            std::thread::sleep(std::time::Duration::from_millis(2));
            app.poll_audio_import();
        }
    }

    fn space(app: &mut App, ch: char) {
        press(app, KeyCode::Char(' '));
        press(app, KeyCode::Char(ch));
    }

    fn audio_tracks(app: &App) -> Vec<usize> {
        (0..app.nav.tracks.len()).filter(|&i| app.nav.tracks[i].kind == TrackKind::Audio).collect()
    }

    /// Space+I lists the audio files beside the MIDI ones; Enter on a loop
    /// with the cursor on an audio track lands it there, at the playhead's
    /// bar, synced by `beats` at the tempo its name says, as long as its
    /// bars. One `u` takes it back; Ctrl+R brings it back without reading
    /// the file again.
    #[test]
    fn space_i_lands_a_loop_on_the_audio_track_synced_as_one_undo_step() {
        let dir = scratch("loop");
        write_loop(&dir.join("break_100bpm.wav"), 48_000, 2, 100.0, 8.0);
        std::fs::write(dir.join("notes.txt"), b"hi").unwrap();
        let mut app = app_in(&dir);
        app.create_audio_track();
        let track = audio_tracks(&app)[0];
        app.engine.transport.set_position(BAR + 100);

        space(&mut app, 'i');
        assert_eq!(app.nav.file_picker.purpose, PickerPurpose::Import);
        let files: Vec<&str> = app.nav.file_picker.entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()).collect();
        assert_eq!(files, vec!["break_100bpm.wav"]);
        press(&mut app, KeyCode::Enter);
        assert!(status(&app).starts_with("importing break_100bpm.wav"), "{}", status(&app));
        finish_import(&mut app);

        let clips = &app.nav.tracks[track].clips;
        assert_eq!(clips.len(), 1);
        assert_eq!((clips[0].start_tick, clips[0].length_ticks), (BAR, 2 * BAR), "not on the bar, or not its two bars");
        let audio = clips[0].audio.as_ref().unwrap();
        assert_eq!((audio.sync, audio.bpm), (phosphor_app::stretch::SyncMode::Beats, Some(100.0)));
        let pcm = audio.takes[0].pcm.clone().unwrap();
        assert_eq!(pcm.sample_rate, 44_100.0, "not converted to the song's rate");
        assert_eq!(status(&app), "imported break_100bpm \u{b7} 2 bars at 100, synced \u{b7} w");
        assert_eq!(app.nav.track_element, TrackElement::Clip(0), "the cursor is not on the clip");

        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[track].clips.is_empty());
        assert_eq!(status(&app), "undo: import audio");
        press_ctrl(&mut app, 'r');
        let back = app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[0].pcm.clone().unwrap();
        assert!(std::sync::Arc::ptr_eq(&back, &pcm), "redo read the file again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On an instrument track, `I` makes a new audio track for the file
    /// below it, named after it — not armed, no input opened, a long file
    /// playing as it is for its length in time — and one undo takes the
    /// track away.
    #[test]
    fn i_on_an_instrument_track_brings_a_file_in_on_a_new_track_below() {
        let dir = scratch("new-track");
        // Four and a third seconds at 90 bpm, not a whole number of bars
        // at any tempo: plays as is.
        write_loop(&dir.join("vocal take.wav"), 44_100, 1, 90.0, 6.5);
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        let before = app.nav.tracks.len();
        press_shift(&mut app, 'I');
        assert!(app.nav.file_picker.open && app.nav.file_picker.purpose == PickerPurpose::Import);
        app.nav.file_picker.focus_named("vocal take.wav");
        press(&mut app, KeyCode::Enter);
        finish_import(&mut app);

        assert_eq!(app.nav.tracks.len(), before + 1);
        let new = &app.nav.tracks[1];
        assert_eq!((new.kind, new.name.as_str(), new.armed, new.monitor), (TrackKind::Audio, "vocal ta", false, false));
        assert!(new.mixer_id.is_some() && new.handle.is_some());
        let clip = &new.clips[0];
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!(audio.sync, phosphor_app::stretch::SyncMode::Off);
        // Four and a third seconds at 120 bpm: two bars and two thirds of
        // a beat.
        assert_eq!(clip.start_tick, 0);
        assert!((clip.length_ticks - (2 * BAR + Transport::PPQ * 2 / 3)).abs() <= 2, "{}", clip.length_ticks);
        // The key that syncs it is kept; that it went on a new track is on
        // the screen, and is let go when the line is full.
        assert_eq!(status(&app), "imported vocal take \u{b7} 0:04, plays as is \u{b7} w syncs");
        assert_eq!(app.nav.track_cursor, 1);

        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.tracks.len(), before, "one undo did not take the track away");
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tracks[1].clips.len(), 1);
        assert!(app.nav.tracks[1].handle.is_some(), "the redone track does not play");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a frozen track `I` still opens the list — an import goes on a
    /// new track and never touches the frozen one — rather than asking to
    /// unfreeze it.
    #[test]
    fn i_on_a_frozen_track_opens_the_list() {
        let dir = scratch("frozen");
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        let track = app.nav.track_cursor;
        app.nav.tracks[track].frozen = Some(phosphor_app::freeze::Frozen {
            path: "song.samples/freeze/synth.wav".into(),
            pcm: None,
            map: std::sync::Arc::new(phosphor_core::tempo_map::TempoMap::default()),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        app.nav.track_selected = false;
        press_shift(&mut app, 'I');
        assert!(!app.nav.confirm_modal.open, "I asked to unfreeze the track");
        assert!(app.nav.file_picker.open && app.nav.file_picker.purpose == PickerPurpose::Import);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An import never cuts a clip that is there: one in the way sends it
    /// to a new track, and the bar says why.
    #[test]
    fn a_clip_in_the_way_sends_the_import_to_a_new_track() {
        let dir = scratch("in-the-way");
        let file = dir.join("hit.wav");
        write_loop(&file, 44_100, 2, 120.0, 4.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.do_import(&file.display().to_string());
        finish_import(&mut app);
        assert_eq!(audio_tracks(&app).len(), 1);
        app.nav.track_cursor = audio_tracks(&app)[0];
        app.do_import(&file.display().to_string());
        finish_import(&mut app);
        assert_eq!(audio_tracks(&app).len(), 2, "the second import did not go on a new track");
        assert_eq!(app.nav.tracks[audio_tracks(&app)[0]].clips.len(), 1, "a clip was cut or stacked");
        assert!(status(&app).ends_with("on a new track"), "{}", status(&app));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Saved, the copy is in the song's own folder and the player's file
    /// is untouched; opened again, the clip plays the same samples. With
    /// the copy deleted, the clip keeps its place, silent, and the open
    /// says something is missing.
    #[test]
    fn an_import_saves_into_the_song_and_a_missing_copy_keeps_its_place() {
        let dir = scratch("save");
        let source = dir.join("drums.wav");
        write_loop(&source, 96_000, 2, 120.0, 6.0);
        let original = std::fs::read(&source).unwrap();
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.do_import(&source.display().to_string());
        finish_import(&mut app);
        let track = audio_tracks(&app)[0];
        let played = app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[0].pcm.clone().unwrap();

        let song = dir.join("song.phos");
        assert!(app.do_save(&song.display().to_string()));
        let take = &app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[0];
        assert!(take.path.starts_with("song.samples"), "{}", take.path.display());
        let copy = dir.join(&take.path);
        assert!(copy.is_file());
        assert_eq!(std::fs::read(&source).unwrap(), original, "the player's file was touched");

        let mut reopened = app_in(&dir);
        reopened.do_load(&song.display().to_string());
        let track = audio_tracks(&reopened)[0];
        let clip = &reopened.nav.tracks[track].clips[0];
        let back = clip.audio.as_ref().unwrap().takes[0].pcm.clone().unwrap();
        assert_eq!(back.data, played.data, "the reopened clip plays other samples");
        assert_eq!(clip.start_tick, 0);

        std::fs::remove_file(&copy).unwrap();
        let mut gone = app_in(&dir);
        gone.do_load(&song.display().to_string());
        let track = audio_tracks(&gone)[0];
        let clip = &gone.nav.tracks[track].clips[0];
        assert!(clip.audio.as_ref().unwrap().is_missing());
        assert_eq!((clip.start_tick, clip.length_ticks), (0, reopened.nav.tracks[audio_tracks(&reopened)[0]].clips[0].length_ticks));
        // Said before the song's folder, so a long path cannot push it off
        // the bar of a 60-column terminal.
        let said: String = gone.live_status().unwrap_or_default().chars().take(60).collect();
        assert!(said.contains("missing"), "the open said nothing a narrow bar shows: {said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy a crash cut short opens playing what was there — and the open
    /// says so in a line a 60-column bar shows whole, where it used to go
    /// red and now would only be quieter.
    #[test]
    fn a_cut_short_copy_says_so_when_the_song_opens() {
        let dir = scratch("cut-open");
        let source = dir.join("drums.wav");
        write_loop(&source, 44_100, 2, 120.0, 8.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.do_import(&source.display().to_string());
        finish_import(&mut app);
        let song = dir.join("song.phos");
        assert!(app.do_save(&song.display().to_string()));
        let track = audio_tracks(&app)[0];
        let copy = dir.join(&app.nav.tracks[track].clips[0].audio.as_ref().unwrap().takes[0].path);
        let name = copy.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&copy).unwrap();
        std::fs::write(&copy, &bytes[..bytes.len() / 2]).unwrap();

        let mut opened = app_in(&dir);
        opened.do_load(&song.display().to_string());
        let said = opened.live_status().unwrap_or_default().to_string();
        assert_eq!(said, format!("{name} is cut short \u{b7} it plays what was there"));
        assert!(said.chars().count() <= 60);
        let clip = &opened.nav.tracks[audio_tracks(&opened)[0]].clips[0];
        assert!(!clip.audio.as_ref().unwrap().is_missing(), "what was there did not come in");
    }

    /// Esc while a long file converts stops it: nothing lands, nothing is
    /// kept, and the bar says so.
    #[test]
    fn esc_stops_an_import_and_nothing_lands() {
        let dir = scratch("esc");
        let long = dir.join("long.wav");
        write_loop(&long, 48_000, 2, 120.0, 240.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.do_import(&long.display().to_string());
        assert!(app.audio_importing());
        press(&mut app, KeyCode::Esc);
        assert!(status(&app).starts_with("stopping the import"), "{}", status(&app));
        finish_import(&mut app);
        assert!(app.nav.tracks.iter().all(|t| t.clips.is_empty()));
        assert_eq!(status(&app), "import stopped \u{b7} nothing was added");
        assert!(app.nav.undo_stack.done().iter().all(|s| s.label != "import audio"), "a stopped import is an undo step");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file dropped on the window — the terminal pastes its path, a space
    /// in it escaped — imports; a paste that is not a file is typed, key by
    /// key, as it always was: `m` mutes. Into a text field, a dropped path
    /// is typed too. While recording, an import is refused.
    #[test]
    fn a_dropped_file_imports_and_any_other_paste_is_typed() {
        let dir = scratch("drop");
        let file = dir.join("my loop.wav");
        write_loop(&file, 44_100, 2, 120.0, 4.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        let track = audio_tracks(&app)[0];
        // As each platform's terminals drop a path with a space in it:
        // escaped on macOS and Linux, quoted on Windows, where a backslash
        // is the path's own separator.
        let dropped = if cfg!(windows) {
            format!("\"{}\"", file.display())
        } else {
            file.display().to_string().replace(' ', "\\ ")
        };
        app.take_paste(&format!("{dropped} "));
        finish_import(&mut app);
        assert_eq!(app.nav.tracks[track].clips.len(), 1, "the drop did not import");

        app.nav.track_selected = false;
        assert!(!app.nav.tracks[track].muted);
        app.take_paste("m");
        assert!(app.nav.tracks[track].muted, "a pasted letter was not typed");
        app.take_paste("/not/a/file.wav");
        assert!(!app.audio_importing(), "a path to nothing imported");

        app.nav.input_modal.open_import_path_in("");
        app.take_paste(&dropped);
        assert_eq!(app.nav.input_modal.buffer, dropped, "a drop into a field was not typed");
        app.nav.input_modal.close();

        app.engine.transport.toggle_record();
        app.do_import(&file.display().to_string());
        assert!(!app.audio_importing());
        assert!(status(&app).starts_with("stop recording first"), "{}", status(&app));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With the clip view up and no track selected — as a song opens —
    /// `j` onto an audio track brings the clip view with it: the header
    /// names the track the tabs and the panel are for, not the one before.
    #[test]
    fn the_clip_view_follows_the_cursor_and_names_one_track() {
        let dir = scratch("follow");
        let mut app = app_in(&dir);
        app.create_instrument_track(InstrumentType::Synth);
        let synth = app.nav.track_cursor;
        app.nav.tracks[synth].name = "bass".into();
        app.nav.tracks[synth].clips = vec![Clip { number: 1, ..Clip::of_notes(0, BAR, vec![phosphor_core::clip::NoteSnapshot::new(60, 100, 0, 480)]) }];
        app.create_audio_track();
        let voice = app.nav.track_cursor;
        app.nav.tracks[voice].name = "voice".into();
        let file = dir.join("v.wav");
        write_loop(&file, 44_100, 1, 90.0, 6.5);
        app.do_import(&file.display().to_string());
        finish_import(&mut app);
        // As a song opens: the first track's clip in view, nothing selected.
        app.nav.track_cursor = synth;
        app.nav.track_selected = false;
        app.nav.track_element = TrackElement::Label;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.clip_view_visible = true;
        app.nav.clip_view_target = Some((synth, 0));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.track_cursor, voice);
        let text = crate::test_support::screen(&app, 140, 40);
        let tabs = text.lines().find(|l| l.contains("[trk fx]")).unwrap_or_default().to_string();
        assert!(tabs.contains("[takes]") && tabs.contains("VOICE"), "the tabs and the header name two tracks: {tabs}");
        assert!(!tabs.contains("BASS"), "{tabs}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A paste never answers a question: a path dropped on a y/n prompt —
    /// whose letters hold a `y` — leaves it asking. And a line a clipboard
    /// ended with `\r\n` is one Enter: a pasted name with it is the name,
    /// not the name and a second Enter on what comes after.
    #[test]
    fn a_paste_never_answers_a_question_and_a_line_ends_once() {
        let dir = scratch("yes");
        let file = dir.join("yay.wav");
        write_loop(&file, 44_100, 2, 120.0, 4.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.nav.confirm_modal.show(ConfirmKind::Unfreeze, "voice is frozen \u{b7} unfreeze it to edit?  y/n");
        app.take_paste(&file.display().to_string());
        assert!(app.nav.confirm_modal.open, "a pasted y answered the question");
        assert!(!app.audio_importing());
        app.nav.confirm_modal.close();

        // On the tracks with nothing selected, where a second Enter would
        // select the track.
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = false;
        app.nav.input_modal.open_named(InputModalKind::RenameTrack, "");
        app.take_paste("drums\r\n");
        assert!(!app.nav.input_modal.open, "the line was not entered");
        let track = audio_tracks(&app)[0];
        assert_eq!(app.nav.tracks[track].name, "drums");
        assert!(!app.nav.track_selected, "a second Enter went on and selected the track");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An imported clip is a clip: `y` and `p` copy it, the copy playing
    /// the same buffer, and the save writes the file once.
    #[test]
    fn an_imported_clip_copies_and_pastes_and_saves_once() {
        let dir = scratch("copy");
        let file = dir.join("pad.wav");
        write_loop(&file, 44_100, 2, 120.0, 4.0);
        let mut app = app_in(&dir);
        app.create_audio_track();
        app.do_import(&file.display().to_string());
        finish_import(&mut app);
        let track = audio_tracks(&app)[0];
        app.yank_clip(0);
        assert!(app.paste_clip_after(0));
        let clips = &app.nav.tracks[track].clips;
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[1].start_tick, clips[0].end_tick());
        let pcm = |i: usize| clips[i].audio.as_ref().unwrap().takes[0].pcm.clone().unwrap();
        assert!(std::sync::Arc::ptr_eq(&pcm(0), &pcm(1)));
        assert!(app.do_save(&dir.join("song.phos").display().to_string()));
        let wavs = std::fs::read_dir(dir.join("song.samples")).unwrap().count();
        assert_eq!(wavs, 1, "one recording, written more than once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
