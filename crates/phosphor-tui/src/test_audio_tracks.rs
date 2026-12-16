//! Audio tracks, end to end through the application: made, saved, opened,
//! taken away and brought back.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::project::TrackKind;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-audio-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_wav(path: &Path, frames: usize) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..frames {
            w.write_sample(((i % 100) as i32 - 50) * 1_000).unwrap();
        }
        w.finalize().unwrap();
    }

    fn take(path: &str, pcm: Option<Arc<SamplePcm>>) -> AudioTake {
        AudioTake { path: PathBuf::from(path), pcm, skip: 32 }
    }

    fn audio_track(app: &App) -> usize {
        app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio).expect("an audio track")
    }

    /// Space A leads with an audio track; Enter on it makes one, as one
    /// undo step. With no interface there is no input, and nothing about
    /// the track is refused — it plays recordings all the same.
    #[test]
    fn space_a_offers_an_audio_track_first() {
        let mut app = app();
        app.nav.instrument_modal.open_for_track();
        assert!(app.nav.instrument_modal.picks_audio_track());
        crate::test_support::press(&mut app, crossterm::event::KeyCode::Enter);
        let index = audio_track(&app);
        assert!(app.nav.tracks[index].armed);
        assert!(app.nav.audio_setup.input.is_none());
        app.perform_undo();
        assert!(app.nav.tracks.iter().all(|t| t.kind != TrackKind::Audio), "undo left the track");

        // One row down is the first instrument, as it always was.
        app.nav.instrument_modal.open_for_track();
        crate::test_support::press(&mut app, crossterm::event::KeyCode::Char('j'));
        assert_eq!(app.nav.instrument_modal.selected(), InstrumentType::ALL[0]);
        assert!(!app.nav.instrument_modal.picks_audio_track());
    }

    /// A new audio track is a strip with nothing in its slot, armed, and the
    /// engine is told exactly that.
    #[test]
    fn a_new_audio_track_is_an_armed_strip_with_no_instrument() {
        let mut app = app();
        let _ = app.drain_mixer_commands();
        app.create_audio_track();
        let index = audio_track(&app);
        let track = &app.nav.tracks[index];
        assert!(track.armed && track.instrument_type.is_none() && track.is_live());
        assert_eq!(index, app.nav.track_cursor, "the new track is not the one selected");
        assert!(app.nav.tracks[index + 1..].iter().all(TrackState::is_bus), "the track is not above the buses");
        let sent = app.drain_mixer_commands();
        assert!(matches!(sent.as_slice(), [MixerCommand::AddTrack { kind: TrackKind::Audio, .. }]));
    }

    /// Saved and opened: the track, its clips, their takes, gain, trim and
    /// latency all come back; a take whose file has gone keeps its clip in
    /// place, silent, and the open says something is missing.
    #[test]
    fn an_audio_track_round_trips_and_a_missing_recording_keeps_its_place() {
        let dir = scratch("round-trip");
        write_wav(&dir.join("voice.wav"), 4_410);
        write_wav(&dir.join("gone.wav"), 4_410);
        let pcm = phosphor_app::sampler::wav::load_wav(&dir.join("voice.wav")).unwrap();

        let mut source = app();
        source.create_audio_track();
        let index = audio_track(&source);
        let mut first = AudioClip::of_take(take("voice.wav", Some(pcm.clone())));
        first.stack(take("voice.wav", Some(pcm.clone())), 0, 0, &phosphor_core::tempo_map::TempoMap::default());
        first.active = 0;
        first.gain = 0.5;
        first.trim = 10;
        let gone_pcm = phosphor_app::sampler::wav::load_wav(&dir.join("gone.wav")).unwrap();
        let second = AudioClip::of_take(take("gone.wav", Some(gone_pcm)));
        source.nav.tracks[index].name = "vox".into();
        source.nav.tracks[index].input = phosphor_core::audio_input::InputChoice::Stereo;
        source.nav.tracks[index].monitor = false;
        source.nav.tracks[index].clips =
            vec![Clip::of_audio(0, 3840, first.clone()), Clip::of_audio(7680, 3840, second)];
        let path = dir.join("song.phos");
        assert!(source.do_save(&path.display().to_string()));
        // The save copied both recordings into the song's own sidecar; the
        // second one then goes missing from it.
        let gone = &source.nav.tracks[index].clips[1].audio.as_ref().unwrap().takes[0].path;
        assert!(gone.starts_with("song.samples"), "the recording was not copied in");
        std::fs::remove_file(dir.join(gone)).unwrap();

        let mut app = app();
        let _ = app.drain_mixer_commands();
        app.do_load(&path.display().to_string());
        let index = audio_track(&app);
        let track = &app.nav.tracks[index];
        assert_eq!(track.name, "vox");
        assert!(track.instrument_type.is_none());
        assert_eq!(track.input, phosphor_core::audio_input::InputChoice::Stereo);
        assert!(!track.monitor, "monitoring came back on");
        let handle = track.handle.as_ref().unwrap();
        assert_eq!(handle.config.input(), phosphor_core::audio_input::InputChoice::Stereo, "the engine records the wrong input");
        assert!(!handle.config.is_monitoring());
        assert_eq!(track.clips.len(), 2);
        let back = track.clips[0].audio.as_ref().unwrap();
        assert_eq!((back.active, back.trim, back.takes.len()), (0, 10, 2));
        assert!((back.gain - 0.5).abs() < 1e-6);
        assert_eq!(back.takes[0].skip, 32);
        assert!(back.takes[0].pcm.is_some());
        let gone = track.clips[1].audio.as_ref().unwrap();
        assert!(gone.is_missing(), "a missing file came back with audio");
        assert_eq!(track.clips[1].start_tick, 7680, "the missing clip lost its place");
        assert!(app.live_status().is_some_and(|s| s.contains("missing")), "the open said nothing");

        // The engine plays the first and keeps the second silent.
        let sent = app.drain_mixer_commands();
        let audio: Vec<bool> = sent
            .iter()
            .filter_map(|c| match c {
                MixerCommand::SetClipAudio { audio, .. } => Some(audio.is_some()),
                _ => None,
            })
            .collect();
        assert_eq!(audio, vec![true, false]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Deleting an audio track and undoing it brings back the same track,
    /// recordings and all, and the engine hears it again.
    #[test]
    fn an_audio_track_deleted_comes_back_with_undo() {
        let mut app = app();
        app.create_audio_track();
        let index = audio_track(&app);
        let pcm = Arc::new(SamplePcm { data: vec![0.2; 100], channels: 1, sample_rate: 44_100.0 });
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 960, AudioClip::of_take(take("a.wav", Some(pcm.clone()))))];
        app.nav.track_cursor = index;
        app.execute_delete(crate::state::ConfirmKind::DeleteTrack);
        assert!(app.nav.tracks.iter().all(|t| t.kind != TrackKind::Audio), "the track was not deleted");
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        let index = audio_track(&app);
        let clip = app.nav.tracks[index].clips[0].audio.as_ref().unwrap();
        assert!(Arc::ptr_eq(clip.takes[0].pcm.as_ref().unwrap(), &pcm), "the recording did not come back");
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::AddTrack { kind: TrackKind::Audio, .. })));
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetClipAudio { audio: Some(_), .. })));
    }

    /// A take from the writer lands on the timeline as one undo step and
    /// reaches the engine; a second one over the same bars stacks on it;
    /// and the first save copies both out of the scratch folder into the
    /// song's own sidecar.
    #[test]
    fn landed_takes_stack_reach_the_engine_and_save_into_the_sidecar() {
        use phosphor_app::audio_track::recorder::Landed;
        let dir = scratch("land");
        let mut app = app();
        app.create_audio_track();
        let index = audio_track(&app);
        let mixer_id = app.nav.tracks[index].mixer_id.unwrap();
        let _ = app.drain_mixer_commands();
        let landed = |file: &str| {
            let path = dir.join(file);
            write_wav(&path, 44_100);
            let pcm = phosphor_app::sampler::wav::load_wav(&path).unwrap();
            Landed { track_id: mixer_id, start_tick: 0, take: AudioTake { path, pcm: Some(pcm), skip: 441 } }
        };

        app.land_audio_take(landed("audio-1.wav"));
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::CreateClip { .. })));
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetClipAudio { clip_index: 0, audio: Some(a), .. } if a.source_start == 441)));
        assert!(app.live_status().is_some_and(|s| s.contains("take")), "the landing said nothing");

        app.land_audio_take(landed("audio-2.wav"));
        let sent = app.drain_mixer_commands();
        assert!(!sent.iter().any(|c| matches!(c, MixerCommand::CreateClip { .. })), "a second take made a second clip");
        let clip = &app.nav.tracks[index].clips[0];
        assert_eq!(clip.audio.as_ref().unwrap().takes.len(), 2);
        assert!(app.live_status().is_some_and(|s| s.contains("take 2")));

        let path = dir.join("song.phos");
        assert!(app.do_save(&path.display().to_string()));
        let takes = &app.nav.tracks[index].clips[0].audio.as_ref().unwrap().takes;
        for take in takes {
            assert!(take.path.starts_with("song.samples"), "{} was not copied in", take.path.display());
            assert!(dir.join(&take.path).exists());
        }

        // Undo peels the newest take; the clip and the first stay.
        app.perform_undo();
        assert_eq!(app.nav.tracks[index].clips[0].audio.as_ref().unwrap().takes.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `u` while an armed audio track records throws the pass in progress
    /// away and keeps rolling — the looper's undo, as for notes.
    #[test]
    fn undo_while_recording_audio_throws_the_pass_away() {
        let mut app = app();
        app.create_audio_track();
        app.engine.transport.toggle_record();
        app.engine.transport.play();
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::DiscardRecording)), "the pass was not thrown away");
        assert!(app.engine.transport.is_recording(), "undo stopped the recording");
    }

    /// An audio track with one clip of two takes, the cursor on the track,
    /// selected.
    fn app_with_takes() -> (App, usize) {
        let mut app = app();
        app.create_audio_track();
        let index = audio_track(&app);
        let pcm = |v: f32| Some(Arc::new(SamplePcm { data: vec![v; 96_000], channels: 1, sample_rate: 48_000.0 }));
        let mut audio = AudioClip::of_take(take("a.wav", pcm(0.2)));
        audio.stack(take("b.wav", pcm(0.4)), 0, 0, &phosphor_core::tempo_map::TempoMap::default());
        app.nav.tracks[index].clips = vec![Clip::of_audio(960, 3840, audio)];
        app.nav.track_cursor = index;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        (app, index)
    }

    /// The input cell sits after the arm switch on an audio track and is
    /// stepped over everywhere else; Enter on it walks the inputs, one undo
    /// step each, and `i` turns monitoring off and on.
    #[test]
    fn the_input_cell_walks_the_inputs_and_i_monitors() {
        use crate::test_support::press;
        use crossterm::event::KeyCode;
        let (mut app, index) = app_with_takes();
        app.nav.track_element = TrackElement::RecordArm;
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Input);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[index].input, phosphor_core::audio_input::InputChoice::Two);
        assert_eq!(
            app.nav.tracks[index].handle.as_ref().unwrap().config.input(),
            phosphor_core::audio_input::InputChoice::Two,
            "the engine was not told"
        );
        assert!(app.live_status().is_some_and(|s| s.contains("in2")));
        app.perform_undo();
        assert_eq!(app.nav.tracks[index].input, phosphor_core::audio_input::InputChoice::One, "undo left the input");

        press(&mut app, KeyCode::Char('i'));
        assert!(!app.nav.tracks[index].monitor);
        assert!(!app.nav.tracks[index].handle.as_ref().unwrap().config.is_monitoring());
        press(&mut app, KeyCode::Char('i'));
        assert!(app.nav.tracks[index].monitor);

        // On an audio track the cursor steps from the input past the
        // instrument rows' chord follow, straight to pan.
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Pan);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.track_element, TrackElement::Input);

        // On an instrument track the cursor steps over the input: from arm
        // to its chord follow, then to pan.
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::RecordArm;
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Follow);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.track_element, TrackElement::Pan);
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(app.nav.track_element, TrackElement::RecordArm);
    }

    /// Locked to an audio clip: `[`/`]` pick the take, `j`/`k` the gain —
    /// a ride is one undo step — and the left edge keeps the sound in time.
    #[test]
    fn a_locked_audio_clip_picks_takes_rides_gain_and_trims_in_time() {
        use crate::test_support::press;
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let (mut app, index) = app_with_takes();
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.element_locked);
        let audio = |app: &App| app.nav.tracks[index].clips[0].audio.clone().unwrap();
        assert_eq!(audio(&app).active, 1, "the newest take is not on top");
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('['));
        assert_eq!(audio(&app).active, 0);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetClipAudio { audio: Some(a), .. } if a.pcm.data[0] == 0.2)));
        press(&mut app, KeyCode::Char('['));
        assert!(app.live_status().is_some_and(|s| s.contains("oldest")));

        for _ in 0..3 {
            press(&mut app, KeyCode::Char('j'));
        }
        let db = 20.0 * audio(&app).gain.log10();
        assert!((db + 3.0).abs() < 0.01, "three presses down is {db} dB");
        app.perform_undo();
        assert!((audio(&app).gain - 1.0).abs() < 1e-6, "a ride was more than one undo step");
        app.perform_undo();
        assert_eq!(audio(&app).active, 1, "picking a take was not undoable");

        // A beat in from the left at 120 bpm: half a second of the take.
        app.nav.tempo_bpm = 120.0;
        let before = audio(&app).engine().unwrap().source_start;
        app.handle_event(crossterm::event::Event::Key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL)));
        let clip = &app.nav.tracks[index].clips[0];
        assert_eq!(clip.start_tick, 960 + 960);
        assert_eq!(clip.audio.as_ref().unwrap().engine().unwrap().source_start, before + 24_000);
    }

    /// Space G opens the card on the screen; the nudge moves and is kept on
    /// the card; `t` sounds the tone and closing the card stops it.
    #[test]
    fn space_g_is_the_audio_setup_card() {
        use crate::test_support::{press, screen};
        use crossterm::event::KeyCode;
        let mut app = app();
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('g'));
        assert!(app.nav.audio_setup.open, "Space G did not open the card");
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("audio setup") && shown.contains("latency"), "{shown}");
        assert!(shown.contains("-- AUDIO --"), "no mode tag");
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(app.nav.audio_setup.nudge_ms, 11);
        press(&mut app, KeyCode::Char('t'));
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetTestTone { on: true })));
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.audio_setup.open);
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::SetTestTone { on: false })), "the tone outlived the card");
    }

    /// The header says what the track records, the lanes draw its takes,
    /// and a missing recording says so — at the smallest size the screen
    /// supports as well as a big one.
    #[test]
    fn the_track_draws_its_input_and_its_waveform_at_any_size() {
        use crate::test_support::screen;
        let (mut app, index) = app_with_takes();
        let mut gone = AudioClip::of_take(take("gone.wav", None));
        gone.gain = 0.5;
        app.nav.tracks[index].clips.push(Clip::of_audio(7680, 3840 * 4, gone));
        app.nav.tracks[index].clips[1].number = 2;
        let big = screen(&app, 140, 40);
        assert!(big.contains("in1"), "the header does not say what the track records");
        assert!(big.contains("2 missing"), "a missing recording does not say so");
        assert!(big.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)), "no waveform in the lanes");
        for (w, h) in [(60, 16), (61, 17), (80, 24), (20, 5)] {
            let _ = screen(&app, w, h);
        }
        // The clip view of an audio track is its takes, not a piano roll.
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(index, 0);
        let view = screen(&app, 140, 40);
        assert!(view.contains("take 2 of 2"), "{view}");
    }

    /// A recording pastes onto an audio track and nowhere else; notes paste
    /// onto an instrument track and not onto an audio one.
    #[test]
    fn recordings_and_notes_each_paste_only_where_they_play() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let synth = app.nav.track_cursor;
        app.create_audio_track();
        let voice = audio_track(&app);
        let pcm = Arc::new(SamplePcm { data: vec![0.2; 100], channels: 1, sample_rate: 44_100.0 });
        app.yanked_clips = vec![Clip::of_audio(0, 960, AudioClip::of_take(take("a.wav", Some(pcm))))];
        app.nav.track_cursor = synth;
        app.paste_clip_to_track();
        assert!(app.nav.tracks[synth].clips.is_empty(), "a recording landed on a synth");
        app.nav.track_cursor = voice;
        app.paste_clip_to_track();
        assert_eq!(app.nav.tracks[voice].clips.len(), 1);

        app.yanked_clips = vec![Clip::of_notes(3840, 960, Vec::new())];
        app.paste_clip_to_track();
        assert_eq!(app.nav.tracks[voice].clips.len(), 1, "notes landed on an audio track");
    }

    /// One take of `value` through the real writer, into `folder`.
    fn record_take(
        writer: &mut phosphor_app::audio_track::recorder::TrackWriter,
        tap: &mut phosphor_core::record_tap::RecordTap,
        folder: &Path,
        value: f32,
    ) -> phosphor_app::audio_track::recorder::Landed {
        use phosphor_app::audio_track::recorder::Event;
        use phosphor_core::record_tap::TakeMark;
        tap.mark(TakeMark::Start { frame: tap.frame(), tick: 0, channels: 1 });
        for _ in 0..4_410 {
            tap.push(value, value);
        }
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        let events = writer.service(folder, Some(0), 44_100);
        events
            .into_iter()
            .find_map(|e| match e {
                Event::Landed(landed) => Some(landed),
                _ => None,
            })
            .expect("the take did not land")
    }

    /// A save must not sweep a take that undo can still bring back, nor
    /// give its name to the next take: record A, delete its clip, save,
    /// record B, undo twice to bring A back, save, reopen — and A is A.
    #[test]
    fn a_take_brought_back_by_undo_keeps_its_own_file() {
        let dir = scratch("undo-file");
        let path = dir.join("song.phos");
        let mut app = app();
        app.create_audio_track();
        let index = audio_track(&app);
        let mixer_id = app.nav.tracks[index].mixer_id.unwrap();
        assert!(app.do_save(&path.display().to_string()));
        let folder = phosphor_app::sampler::sidecar::sidecar_dir(&path);
        let (mut tap, reader, _keep) = phosphor_core::record_tap::record_tap(44_100);
        let mut writer = phosphor_app::audio_track::recorder::TrackWriter::new(mixer_id, reader);

        let a = record_take(&mut writer, &mut tap, &folder, 0.25);
        app.land_audio_take(a);
        app.nav.track_cursor = index;
        app.nav.track_element = TrackElement::Clip(0);
        app.execute_delete(ConfirmKind::DeleteClip);
        assert!(app.nav.tracks[index].clips.is_empty());
        assert!(app.do_save(&path.display().to_string()));

        let b = record_take(&mut writer, &mut tap, &folder, -0.5);
        let b_name = b.take.path.file_name().unwrap().to_owned();
        app.land_audio_take(b);
        app.perform_undo();
        app.perform_undo();
        let clips = &app.nav.tracks[index].clips;
        assert_eq!(clips.len(), 1, "undo did not bring A back");
        let a_take = &clips[0].audio.as_ref().unwrap().takes[0];
        assert_ne!(a_take.path.file_name().unwrap(), b_name, "B was given A's name");
        assert!(app.do_save(&path.display().to_string()));

        let mut reopened = self::app();
        reopened.do_load(&path.display().to_string());
        let index = audio_track(&reopened);
        let back = reopened.nav.tracks[index].clips[0].audio.as_ref().unwrap();
        let pcm = back.takes[0].pcm.as_ref().expect("A's file is gone");
        assert!(pcm.data.iter().all(|&s| (s - 0.25).abs() < 1e-6), "A plays something else");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
