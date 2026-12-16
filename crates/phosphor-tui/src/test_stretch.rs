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
        assert!(flash.contains("loop at 100 bpm"), "{flash}");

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
        assert!(follow::bring_current(&mut offline, &tempo, &std::sync::atomic::AtomicBool::new(false)));
        let job = phosphor_app::stretch::Job::for_tempo(&pcm, SyncMode::Beats, 120.0, 100.0);
        let live_render = job.render(&mut |_| true).unwrap();
        let exported = &offline[0].sampler.as_deref().unwrap().pads[39].layers[0];
        assert_eq!(*exported.follow.as_ref().unwrap().pcm, live_render, "the export made a different render");
    }
}
