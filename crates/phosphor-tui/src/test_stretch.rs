//! Journeys through time-stretch: a loop loaded onto a pad learns its tempo
//! and follows the song's, through tempo changes, undo and a session.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::sampler::{LayerState, SamplerState};
    use phosphor_app::stretch::{follow, SyncMode};
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::tempo_map::TempoMap;
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::{PadLayer, SamplePcm};

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, settle_stretch, type_line};

    const RATE: u32 = 44_100;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-stretch-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A one-bar loop at `bpm`: a click on every beat.
    fn write_loop(path: &std::path::Path, bpm: f64) {
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let beat = f64::from(RATE) * 60.0 / bpm;
        let frames = (beat * 4.0).round() as usize;
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..frames {
            let into = (i as f64 % beat) as f32;
            let s = (-into / 400.0).exp() * (into * 0.2).sin();
            w.write_sample((s * 20_000.0) as i32).unwrap();
        }
        w.finalize().unwrap();
    }

    fn sampler_app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.create_instrument_track(InstrumentType::Sampler);
        app.nav.focused_pane = Pane::ClipView;
        app
    }

    fn load_typed(app: &mut App, path: &std::path::Path) {
        press(app, KeyCode::Char('a'));
        press(app, KeyCode::Char('/'));
        type_line(app, &path.display().to_string());
        press(app, KeyCode::Enter);
    }

    fn layer(app: &App) -> &LayerState {
        let sampler: &SamplerState = app.nav.tracks.iter().find_map(|t| t.sampler.as_deref()).unwrap();
        &sampler.current().layers[0]
    }

    /// The layers the engine was last handed for the pad under the cursor.
    fn sent_layers(commands: &[MixerCommand]) -> Vec<PadLayer> {
        commands
            .iter()
            .rev()
            .find_map(|c| match c {
                MixerCommand::SetSamplerPad { layers, .. } => Some(layers.clone()),
                MixerCommand::SetSamplerRange { pads, .. } => pads.first().map(|p| p.2.clone()),
                _ => None,
            })
            .expect("the engine was never handed the pad")
    }

    fn set_tempo(app: &mut App, bpm: f64) {
        app.change_tempo_map(TempoMap::constant((bpm * 100.0) as u32), "tempo", None);
    }

    #[test]
    fn a_loaded_loop_learns_its_tempo_and_follows_the_songs() {
        let dir = scratch("follow");
        let wav = dir.join("loop 100bpm.wav");
        write_loop(&wav, 100.0);
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        let loaded = layer(&app);
        assert_eq!((loaded.sync, loaded.bpm), (SyncMode::Beats, Some(100.0)));
        let source = Arc::clone(loaded.pcm.as_ref().unwrap());
        let flash = app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        assert!(flash.contains("100 bpm (name)"), "{flash}");

        // The song is at 120. Until the render lands, the pad plays the
        // recording as it is.
        let _ = app.drain_mixer_commands();
        app.follow_tempo();
        assert!(app.drain_mixer_commands().is_empty(), "a pending render sent the pad");
        settle_stretch(&mut app);
        let sent = sent_layers(&app.drain_mixer_commands());
        let render = Arc::clone(&layer(&app).follow.as_ref().unwrap().pcm);
        assert!(Arc::ptr_eq(&sent[0].pcm, &render), "the engine was not handed the render");
        assert!(!Arc::ptr_eq(&render, &source));
        let expected = (source.frames() as f64 * 100.0 / 120.0).round() as u64;
        assert!(render.frames().abs_diff(expected) <= 1, "{} frames, wanted {expected}", render.frames());
        assert_eq!(sent[0].end_frame, render.frames());

        // A new tempo, a new render; undo brings the old one back from the
        // table without making it again.
        set_tempo(&mut app, 90.0);
        settle_stretch(&mut app);
        let at_90 = Arc::clone(&layer(&app).follow.as_ref().unwrap().pcm);
        assert!(at_90.frames() > source.frames());
        press(&mut app, KeyCode::Char('u'));
        app.follow_tempo();
        assert!(Arc::ptr_eq(&layer(&app).follow.as_ref().unwrap().pcm, &render), "undo did not find the 120 render");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Repitch needs no render: the speed reaches the engine on the next
    /// frame.
    #[test]
    fn repitch_is_a_speed_and_needs_no_render() {
        let dir = scratch("repitch");
        let wav = dir.join("loop 100bpm.wav");
        write_loop(&wav, 100.0);
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        let track = app.nav.tracks.iter_mut().find(|t| t.sampler.is_some()).unwrap();
        track.sampler.as_deref_mut().unwrap().current_mut().layers[0].sync = SyncMode::Repitch;
        let _ = app.drain_mixer_commands();
        app.follow_tempo();
        let sent = sent_layers(&app.drain_mixer_commands());
        assert_eq!(sent[0].speed, 1.2);
        assert!(Arc::ptr_eq(&sent[0].pcm, layer(&app).pcm.as_ref().unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A kick is not a loop: it loads unsynced and nothing is rendered.
    #[test]
    fn a_one_shot_loads_unsynced() {
        let dir = scratch("oneshot");
        let wav = dir.join("kick.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for i in 0..20_000 {
            w.write_sample(((-(i as f32) / 3_000.0).exp() * 10_000.0 * (i as f32 * 0.01).sin()) as i32).unwrap();
        }
        w.finalize().unwrap();
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        assert_eq!(layer(&app).sync, SyncMode::Off);
        app.follow_tempo();
        assert!(layer(&app).follow.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The export renders a loop whose render is still pending, by the same
    /// function: the file plays what the pad will play once it lands.
    #[test]
    fn an_export_renders_a_pending_loop_the_way_it_will_play() {
        let pcm = Arc::new(SamplePcm {
            data: (0..96_000).map(|i| if i % 24_000 < 200 { 0.8 } else { 0.0 }).collect(),
            channels: 1,
            sample_rate: 48_000.0,
        });
        let mut live = LayerState::from_wav("loop 120bpm.wav".into(), Arc::clone(&pcm));
        live.sync = SyncMode::Beats;
        live.bpm = Some(120.0);
        let mut state = SamplerState::new();
        state.pads[39].layers.push(live);
        let mut track = phosphor_app::state::TrackState::new("s", 0, false, phosphor_core::project::TrackKind::Instrument, Vec::new());
        track.sampler = Some(Box::new(state));
        let mut offline = vec![track.clone()];
        let tempo = TempoMap::constant(10_000);
        let (no, quiet) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicBool::new(false));
        assert!(follow::bring_current(&mut offline, &tempo, &no, &quiet));
        let job = phosphor_app::stretch::Job::for_tempo(&pcm, SyncMode::Beats, 120.0, 100.0);
        let live_render = job.render(&mut |_| true).unwrap();
        let exported = &offline[0].sampler.as_deref().unwrap().pads[39].layers[0];
        assert_eq!(*exported.follow.as_ref().unwrap().pcm, *live_render.pcm, "the export made a different render");
    }

    /// Walk the panel's cursor to `knob` with `j`, the way a player does.
    fn to_knob(app: &mut App, knob: usize) {
        while app.nav.clip_view.sampler.knob < knob {
            press(app, KeyCode::Char('j'));
        }
    }

    /// The panel's two controls: sync steps through its four words, bpm
    /// halves and doubles, a digit types it — each change one undo step, and
    /// the panel and the bottom bar say what the keys do.
    #[test]
    fn sync_and_bpm_are_turned_typed_and_undone_on_the_panel() {
        use phosphor_app::sampler::knobs::PadKnob;
        let dir = scratch("panel");
        let wav = dir.join("loop 100bpm.wav");
        write_loop(&wav, 100.0);
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        let shown = crate::test_support::screen(&app, 120, 40);
        assert!(shown.contains("sync") && shown.contains("beats"), "the panel does not show sync:\n{shown}");

        to_knob(&mut app, PadKnob::BPM_SLOT - 1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(layer(&app).sync, SyncMode::Smooth);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(layer(&app).sync, SyncMode::Beats, "a sync turn did not undo");

        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        let bar = crate::test_support::screen(&app, 120, 40);
        assert!(bar.contains("type a number"), "the hold does not say a number types:\n{bar}");
        crate::test_support::press_shift(&mut app, 'H');
        assert_eq!(layer(&app).bpm, Some(50.0), "H did not halve");
        crate::test_support::press_shift(&mut app, 'L');
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(layer(&app).bpm, Some(101.0));
        type_line(&mut app, "92.5");
        press(&mut app, KeyCode::Enter);
        assert_eq!(layer(&app).bpm, Some(92.5), "a typed tempo did not land");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(layer(&app).bpm, Some(101.0), "the typed tempo was not its own undo step");

        // A nonsense tempo is refused in words and changes nothing.
        press(&mut app, KeyCode::Enter);
        type_line(&mut app, "9999");
        press(&mut app, KeyCode::Enter);
        assert_eq!(layer(&app).bpm, Some(101.0));
        let flash = app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        assert!(flash.contains("type the tempo again"), "{flash}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A sound whose tempo nothing can tell, synced: it takes the song's,
    /// so nothing moves, and the player is told how to set the real one.
    #[test]
    fn syncing_a_sound_of_unknown_tempo_says_so() {
        use phosphor_app::sampler::knobs::PadKnob;
        let dir = scratch("unknown");
        let wav = dir.join("hit.wav");
        let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&wav, spec).unwrap();
        for i in 0..20_000 {
            w.write_sample(((-(i as f32) / 3_000.0).exp() * 10_000.0 * (i as f32 * 0.01).sin()) as i32).unwrap();
        }
        w.finalize().unwrap();
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        assert_eq!((layer(&app).sync, layer(&app).bpm), (SyncMode::Off, None));
        to_knob(&mut app, PadKnob::BPM_SLOT - 1);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!((layer(&app).sync, layer(&app).bpm), (SyncMode::Beats, Some(120.0)));
        let flash = app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        assert!(flash.contains("unknown"), "{flash}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An audio clip, locked on the timeline: `w` syncs it from the song's
    /// tempo at the clip, `>` and `}` move that tempo, a digit types it,
    /// the clip view says so, and each change undoes.
    #[test]
    fn an_audio_clip_is_synced_and_its_tempo_set_from_the_timeline() {
        use phosphor_app::state::{AudioClip, AudioTake, Clip};
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
        let pcm = Arc::new(SamplePcm { data: vec![0.2; 96_000], channels: 1, sample_rate: 48_000.0 });
        let take = AudioTake { path: "a.wav".into(), pcm: Some(pcm), skip: 0 };
        app.nav.tracks[index].clips = vec![Clip::of_audio(960, 3840, AudioClip::of_take(take))];
        app.nav.track_cursor = index;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        let audio = |app: &App| app.nav.tracks[index].clips[0].audio.clone().unwrap();

        press(&mut app, KeyCode::Char('w'));
        assert_eq!((audio(&app).sync, audio(&app).bpm), (SyncMode::Beats, Some(120.0)));
        press(&mut app, KeyCode::Char('>'));
        press(&mut app, KeyCode::Char('}'));
        assert_eq!(audio(&app).bpm, Some(242.0));
        type_line(&mut app, "96");
        press(&mut app, KeyCode::Enter);
        assert_eq!(audio(&app).bpm, Some(96.0));
        let flash = app.status_message.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        assert!(flash.contains("made at 96 bpm"), "{flash}");
        let bar = crate::test_support::screen(&app, 120, 40);
        assert!(bar.contains("sync") && bar.contains("bpm"), "the bottom bar hides the clip's tempo keys:\n{bar}");

        app.perform_undo();
        assert_eq!(audio(&app).bpm, Some(242.0), "a typed tempo was not its own step");
        app.perform_undo();
        assert_eq!(audio(&app).bpm, Some(120.0), "a nudge ride was not one step");
        app.perform_undo();
        assert_eq!(audio(&app).sync, SyncMode::Off, "sync on was not undoable");

        // The clip's own view reads it back.
        press(&mut app, KeyCode::Char('w'));
        app.nav.clip_view_target = Some((index, 0));
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        let view = crate::test_support::screen(&app, 120, 40);
        assert!(view.contains("sync beats"), "the clip view does not say its sync:\n{view}");
    }

    /// The panel and the clip view fit the smallest terminal with the new
    /// lines in them.
    #[test]
    fn the_new_lines_fit_the_smallest_terminal() {
        let dir = scratch("small");
        let wav = dir.join("loop 100bpm.wav");
        write_loop(&wav, 100.0);
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        to_knob(&mut app, phosphor_app::sampler::knobs::PadKnob::BPM_SLOT);
        for (w, h) in [(60, 16), (61, 17), (40, 10), (1, 1)] {
            let _ = crate::test_support::screen(&app, w, h);
        }
        let shown = crate::test_support::screen(&app, 60, 16);
        assert!(shown.contains("bpm"), "the held control is off the screen at 60x16:\n{shown}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recording synced from 100 bpm in a 120 song, its left edge trimmed
    /// a beat: the hit that was on beat 2 stays on beat 2 in the export —
    /// the edge moved a beat of the recording, not half a second of it.
    #[test]
    fn a_trimmed_synced_clip_keeps_its_hits_on_their_beats() {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_app::state::{AudioClip, AudioTake, Clip};
        const SR: usize = 48_000;
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: SR as u32 }, false, false);
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
        // A hit on every beat at 100 bpm, each from silence.
        let beat = SR * 60 / 100;
        let mut data = vec![0.0f32; beat * 8];
        for k in 0..8 {
            for i in 0..6_000 {
                data[k * beat + i] = (-(i as f32) / 600.0).exp() * (i as f32 * 0.2).sin();
            }
        }
        let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: SR as f32 });
        let mut audio = AudioClip::of_take(AudioTake { path: "hits.wav".into(), pcm: Some(pcm), skip: 0 });
        // Repitch: its line is the tempo's own, with no hit to snap to, so
        // an edge in the wrong place shows as a hit in the wrong place.
        audio.sync = SyncMode::Repitch;
        audio.bpm = Some(100.0);
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 8 * 960, audio)];
        app.nav.track_cursor = index;
        app.move_clip_left_edge(0, 1);
        assert_eq!(app.nav.tracks[index].clips[0].start_tick, 960);

        let song = Song::of(&app.nav);
        let mut out = Vec::new();
        render::render(&song, Span { start: 0, end: 8 * 960, tail: false }, SR as u32, 1, &Progress::default(), |block| {
            out.extend(block.iter().step_by(2).copied());
            Ok(())
        })
        .unwrap();
        // Beat 2 of the song, half a second in at 120: the first sound.
        let first = out.iter().position(|s| s.abs() > 0.05).expect("the clip is silent");
        let want = SR / 2;
        assert!(first.abs_diff(want) < 120, "the trimmed clip's first hit is at {first}, not {want}");
        // And the next hit is a beat of the song after it.
        let next = out[first + 3_000..].iter().position(|s| s.abs() > 0.05).unwrap() + first + 3_000;
        assert!(next.abs_diff(want + SR / 2) < 120, "the next hit is at {next}");
    }

    /// Undo on a synced layer whose render the table has: the engine is
    /// handed the render in the same step — never the plain recording
    /// first and the render a frame later.
    #[test]
    fn an_undo_hands_the_engine_the_render_at_once() {
        use phosphor_app::sampler::knobs::PadKnob;
        let dir = scratch("undo-render");
        let wav = dir.join("loop 100bpm.wav");
        write_loop(&wav, 100.0);
        let mut app = sampler_app();
        load_typed(&mut app, &wav);
        settle_stretch(&mut app);
        let render = Arc::clone(&layer(&app).follow.as_ref().unwrap().pcm);
        // A turn of the layer's level: an undo step that keeps the render.
        to_knob(&mut app, PadKnob::PAD_CONTROLS);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Esc);
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        let sent: Vec<PadLayer> = app
            .drain_mixer_commands()
            .iter()
            .filter_map(|c| match c {
                MixerCommand::SetSamplerPad { layers, .. } => Some(layers.clone()),
                MixerCommand::SetSamplerRange { pads, .. } => pads.first().map(|p| p.2.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!sent.is_empty(), "the undo sent the engine nothing");
        assert!(sent.iter().all(|l| Arc::ptr_eq(&l.pcm, &render)), "the undo sent the plain recording first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Clicks five milliseconds long, one a beat at 100, on an audio clip
    /// synced by `beats` in a 120 song: the export has them half a second
    /// apart, the song's beat — not the recording's six tenths.
    #[test]
    fn a_click_loop_synced_by_beats_exports_on_the_songs_beat() {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_app::state::{AudioClip, AudioTake, Clip};
        const SR: usize = 48_000;
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: SR as u32 }, false, false);
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
        let beat = SR * 60 / 100;
        let mut data = vec![0.0f32; beat * 8];
        for k in 0..8 {
            for i in 0..SR / 200 {
                data[k * beat + i] = (i as f32 * 0.5).sin() * 0.8;
            }
        }
        let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: SR as f32 });
        let mut audio = AudioClip::of_take(AudioTake { path: "clicks.wav".into(), pcm: Some(pcm), skip: 0 });
        audio.sync = SyncMode::Beats;
        audio.bpm = Some(100.0);
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 8 * 960, audio)];
        let song = Song::of(&app.nav);
        let mut out = Vec::new();
        render::render(&song, Span { start: 0, end: 8 * 960, tail: false }, SR as u32, 1, &Progress::default(), |block| {
            out.extend(block.iter().step_by(2).copied());
            Ok(())
        })
        .unwrap();
        // The click at 0 opens under the clip's 5 ms edge fade; the rest
        // arrive at full level on the song's beat.
        for k in 1..8 {
            let want = k * SR / 2;
            let found = out[want - 2_400..].iter().position(|s| s.abs() > 0.2).map(|i| i + want - 2_400);
            assert!(found.is_some_and(|f| f.abs_diff(want) <= 96), "click {k} at {found:?}, wanted {want}");
        }
    }

    /// In a song whose tempo changes, a synced clip moved and the move
    /// undone: the engine is never handed the plain recording — not when
    /// the old place's render is still in the table, and not when it has
    /// been let go, when the clip plays the render it had until the right
    /// one is made again.
    #[test]
    fn undoing_a_synced_clip_move_never_plays_it_plain() {
        use phosphor_app::state::{AudioClip, AudioTake, Clip};
        use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};
        const SR: usize = 48_000;
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: SR as u32 }, false, false);
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.kind == phosphor_core::project::TrackKind::Audio).unwrap();
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }, TempoPoint { tick: 4 * 960, centibpm: 9_000, ramp: false }],
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
        );
        app.change_tempo_map(map, "tempo", None);
        let data: Vec<f32> = (0..SR * 2).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        let recording = Arc::new(SamplePcm { data, channels: 1, sample_rate: SR as f32 });
        let mut audio = AudioClip::of_take(AudioTake { path: "pad.wav".into(), pcm: Some(Arc::clone(&recording)), skip: 0 });
        audio.sync = SyncMode::Smooth;
        audio.bpm = Some(100.0);
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 4 * 960, audio)];
        app.nav.track_cursor = index;
        let settle_clip = |app: &mut App| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while follow::clip_is_pending(&app.nav.tracks[index].clips[0], &app.nav.tempo) {
                app.follow_tempo();
                assert!(std::time::Instant::now() < deadline, "the render never landed");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            app.follow_tempo();
        };
        let plain_sends = |app: &App| {
            app.drain_mixer_commands()
                .iter()
                .filter(|c| matches!(c, MixerCommand::SetClipAudio { audio: Some(a), .. } if Arc::ptr_eq(&a.pcm, &recording)))
                .count()
        };
        settle_clip(&mut app);
        app.move_clip(0, 1);
        settle_clip(&mut app);
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        assert_eq!(plain_sends(&app), 0, "the undo played the clip plain with its render in the table");
        assert_eq!(app.nav.tracks[index].clips[0].start_tick, 0);

        // Again, with the table emptied as a long evening empties it.
        app.perform_redo();
        settle_clip(&mut app);
        app.stretch = phosphor_app::stretch::Renders::default();
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        assert_eq!(plain_sends(&app), 0, "the undo played the clip plain once its render was let go");
        assert!(app.nav.tracks[index].clips[0].audio.as_ref().unwrap().follow.is_some());
    }
}
