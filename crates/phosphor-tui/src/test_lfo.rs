//! Journeys with LFOs: `~` on a control, the panel, the rows in `[trk fx]`,
//! undo, a frozen track, a save and an open — played through the keys.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::lfo::{Division, Target};
    use phosphor_app::state::{
        ClipTab, ClipViewFocus, ConfirmKind, FxInstance, FxPanelTab, FxType, InstrumentType, Pane, TrackElement,
        TransportElement,
    };
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;
    use phosphor_dsp::synth::{P_CUTOFF, P_PATCH};

    use crate::app::App;
    use crate::test_support::{press, press_ctrl, screen};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// A Phosphor Synth track with its panel open and the cursor on
    /// `param`.
    fn synth_on(param: usize) -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = param;
        let _ = app.drain_mixer_commands();
        app
    }

    fn flash(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    fn tilde(app: &mut App) {
        press(app, KeyCode::Char('~'));
    }

    fn lfo_on(app: &App, target: Target) -> Option<phosphor_app::lfo::Lfo> {
        let track = app.nav.current_track()?;
        track.lfos.get(track.lfos.slot_of(target)?).copied()
    }

    /// The SetLfo commands sent since the last look, as (slot, held).
    fn sent_lfos(app: &App) -> Vec<(usize, bool)> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::SetLfo { slot, spec, .. } => Some((slot, spec.is_some())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tilde_puts_an_lfo_on_a_knob_and_tilde_again_opens_it() {
        let mut app = synth_on(P_CUTOFF);
        let base = app.nav.current_track().unwrap().synth_params[P_CUTOFF];
        tilde(&mut app);
        let lfo = lfo_on(&app, Target::Instrument(P_CUTOFF)).expect("no LFO on the cutoff");
        assert_eq!(lfo.division, Division::DEFAULT);
        assert_eq!(flash(&app), "cutoff wobbles \u{00b7} sine 1/1 \u{00b1}25% \u{00b7} ~ shapes it");
        let sent = app.drain_mixer_commands();
        assert!(
            sent.iter().any(|c| matches!(c, MixerCommand::SetLfo { spec: Some(spec), .. } if spec.base == base)),
            "the engine was not told the LFO with the knob's setting"
        );
        assert_eq!(app.nav.current_track().unwrap().synth_params[P_CUTOFF], base, "the LFO wrote the knob");

        tilde(&mut app);
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("-- LFO --"), "{shown}");
        assert!(shown.contains("\u{223F} cutoff"), "{shown}");
        assert!(shown.contains("rate  1/1"), "{shown}");

        // Down to the rate, two presses faster: one sweep, one undo.
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(lfo_on(&app, Target::Instrument(P_CUTOFF)).unwrap().division.label(), "1/2");
        assert!(sent_lfos(&app).contains(&(0, true)), "the turn did not reach the engine");
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(lfo_on(&app, Target::Instrument(P_CUTOFF)).unwrap().division, Division::DEFAULT, "one u, the whole sweep");
        assert!(app.nav.lfo.open.is_some(), "undo closed the panel on an LFO that is still there");

        press(&mut app, KeyCode::Esc);
        assert!(app.nav.lfo.open.is_none());
        assert!(!screen(&app, 100, 30).contains("-- LFO --"));

        // The add, undone and redone, with the engine told each time.
        press(&mut app, KeyCode::Char('u'));
        assert!(lfo_on(&app, Target::Instrument(P_CUTOFF)).is_none(), "undo left the LFO");
        assert!(sent_lfos(&app).contains(&(0, false)), "the engine kept the LFO");
        press_ctrl(&mut app, 'r');
        assert!(lfo_on(&app, Target::Instrument(P_CUTOFF)).is_some(), "redo did not bring it back");
        assert!(sent_lfos(&app).contains(&(0, true)));
    }

    #[test]
    fn a_switch_and_a_bus_say_why_not() {
        let mut app = synth_on(P_PATCH);
        tilde(&mut app);
        assert_eq!(flash(&app), "a switch can't wobble \u{00b7} pick a knob");
        assert!(app.nav.current_track().unwrap().lfos.is_empty());

        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = TransportElement::Metronome;
        tilde(&mut app);
        assert_eq!(flash(&app), "a switch can't wobble \u{00b7} pick a knob");

        let bus = app.nav.tracks.iter().position(|t| t.is_bus()).unwrap();
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_cursor = bus;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Volume;
        tilde(&mut app);
        assert_eq!(flash(&app), "LFOs live on tracks for now");
        assert!(app.nav.tracks[bus].lfos.is_empty());
    }

    /// A track with an LFO on its pan, from the strip, and the chain tab
    /// open with the cursor on the LFO's row.
    fn panned() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Pan;
        tilde(&mut app);
        assert!(lfo_on(&app, Target::Pan).is_some(), "no LFO on the pan: {}", flash(&app));
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        let _ = app.drain_mixer_commands();
        app
    }

    #[test]
    fn the_chain_lists_an_lfo_and_mutes_removes_and_brings_it_back() {
        let mut app = panned();
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("\u{223F} pan 1/1 \u{00b1}25%"), "{shown}");

        press(&mut app, KeyCode::Char('m'));
        assert!(lfo_on(&app, Target::Pan).unwrap().muted);
        assert_eq!(flash(&app), "pan lfo off \u{00b7} on its knob");
        assert!(screen(&app, 100, 30).contains("\u{223F} pan 1/1 off"));

        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::RemoveLfo);
        assert!(screen(&app, 100, 30).contains("Remove the LFO on pan?  y/n"));
        press(&mut app, KeyCode::Char('y'));
        assert!(lfo_on(&app, Target::Pan).is_none());
        assert_eq!(flash(&app), "LFO off pan \u{00b7} u brings it back");
        press(&mut app, KeyCode::Char('u'));
        assert!(lfo_on(&app, Target::Pan).is_some_and(|l| l.muted), "undo did not bring back the muted LFO");
    }

    #[test]
    fn copied_settings_paste_onto_another_lfo_and_keep_its_control() {
        let mut app = panned();
        // A second LFO, on the cutoff, shaped differently.
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        tilde(&mut app);
        tilde(&mut app);
        press(&mut app, KeyCode::Char('l'));
        let shaped = lfo_on(&app, Target::Instrument(P_CUTOFF)).unwrap();
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(flash(&app), "lfo copied \u{00b7} p on another LFO pastes it");
        press(&mut app, KeyCode::Esc);

        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Char('p'));
        let pasted = lfo_on(&app, Target::Pan).unwrap();
        assert_eq!(pasted.shape, shaped.shape);
        assert_eq!(pasted.seed, shaped.seed, "a copy steps in step");
        assert_eq!(pasted.target, Target::Pan, "the paste moved the LFO");
        assert_eq!(flash(&app), "pasted onto pan \u{00b7} u undoes");
        press(&mut app, KeyCode::Char('u'));
        assert_ne!(lfo_on(&app, Target::Pan).unwrap().shape, shaped.shape);
    }

    #[test]
    fn an_lfo_on_an_effect_goes_with_it_and_comes_back_with_it() {
        let mut app = synth_on(P_CUTOFF);
        let index = app.nav.track_cursor;
        for fx in [FxType::Eq, FxType::Reverb] {
            let outcome = app.nav.add_fx(fx);
            app.apply_fx_add(outcome);
        }
        let reverb = app.nav.tracks[index].fx_chain.iter().position(|f| f.fx_type == FxType::Reverb).unwrap();
        // The reverb's panel, the cursor on its mix.
        app.nav.clip_view.fx.open(reverb);
        app.nav.clip_view.clip_tab = ClipTab::Fx;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.fx.band = phosphor_dsp::fx::reverb::PARAM_MIX;
        tilde(&mut app);
        let on_mix = Target::Effect { slot: reverb, param: phosphor_dsp::fx::reverb::PARAM_MIX };
        assert!(lfo_on(&app, on_mix).is_some(), "{}", flash(&app));
        assert_eq!(flash(&app), "rvb mix wobbles \u{00b7} sine 1/1 \u{00b1}25%", "a long line gives up its tail first");

        // The EQ in front taken out: the LFO follows the reverb up a slot.
        press(&mut app, KeyCode::Esc);
        app.nav.clip_view.focus = ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.tracks[index].fx_chain.len(), 1);
        let moved = Target::Effect { slot: 0, param: phosphor_dsp::fx::reverb::PARAM_MIX };
        assert!(lfo_on(&app, moved).is_some(), "the LFO lost its effect");

        // The reverb taken out: the LFO goes with it, and one u brings both.
        app.nav.clip_view.fx_cursor = 0;
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tracks[index].lfos.is_empty(), "the LFO outlived its effect");
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('u'));
        assert!(lfo_on(&app, moved).is_some(), "undo brought the effect back without its LFO");
        assert!(sent_lfos(&app).contains(&(0, true)), "the engine was not told it came back");
    }

    #[test]
    fn a_frozen_track_asks_and_its_strip_plays_on() {
        let mut app = synth_on(P_CUTOFF);
        let index = app.nav.track_cursor;
        // Frozen as far as the keys can tell: its audio's file need not be
        // there for an edit to have to ask.
        app.nav.tracks[index].frozen = Some(phosphor_app::freeze::Frozen {
            path: "frozen.wav".into(),
            pcm: None,
            map: std::sync::Arc::clone(&app.nav.tempo),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        tilde(&mut app);
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::Unfreeze);
        assert!(app.nav.confirm_modal.open);
        press(&mut app, KeyCode::Char('n'));
        assert!(app.nav.tracks[index].lfos.is_empty(), "an LFO went on a frozen instrument");

        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Pan;
        tilde(&mut app);
        assert!(!app.nav.confirm_modal.open, "the strip asked to unfreeze");
        assert!(lfo_on(&app, Target::Pan).is_some());
    }

    #[test]
    fn a_song_keeps_its_lfos_and_the_knobs_they_swing_round() {
        let dir = std::env::temp_dir().join(format!("phosphor-lfo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wobble.phos");
        let mut app = synth_on(P_CUTOFF);
        app.nav.current_track_mut().unwrap().synth_params[P_CUTOFF] = 0.42;
        tilde(&mut app);
        tilde(&mut app);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Esc);
        let saved = app.nav.current_track().unwrap().lfos;
        assert!(app.do_save(&path.display().to_string()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"instrument/31\""), "{text}");
        assert!(text.contains("\"base\": 0.42"), "{text}");

        let mut opened = app_open(&path);
        let track = opened.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Synth)).unwrap();
        assert_eq!(track.lfos, saved);
        assert_eq!(track.synth_params[P_CUTOFF], 0.42);
        let sent = opened.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::SetLfo { spec: Some(_), .. })), "the open did not tell the engine");
        assert!(opened.do_save(&path.display().to_string()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "a second save differs from the first");
    }

    fn app_open(path: &std::path::Path) -> App {
        let mut app = app();
        app.do_load(&path.display().to_string());
        app
    }

    /// A plugin's saved state need not hold the setting an LFO swings
    /// round — saved mid-swing, it holds the swing. The song keeps the
    /// setting, and an open puts it back over what the plugin reads back,
    /// on the screen and in the plugin, before the LFO is started.
    #[test]
    fn an_open_puts_a_plugins_lfo_controls_back_on_their_knobs() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::plugins::Format;
        let dir = std::env::temp_dir().join(format!("phosphor-lfo-plugin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("plugins.phos");

        let mut app = app();
        let sine = fixture_plugin_as(Format::Vst3, &phosphor_test_plugin::vst3::id("sine"), true);
        let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
        app.create_instrument_track(InstrumentType::Plugin(sine));
        let outcome = app.nav.add_fx(FxType::Plugin(gain));
        app.apply_fx_add(outcome);
        let track = app.nav.current_track_mut().unwrap();
        // The settings the LFOs swing round — which the plugins, never
        // having run a block here, do not hold: their states save their
        // defaults, as a state saved mid-swing saves the swing.
        track.synth_params[0] = 0.25;
        track.fx_chain[0].params[0] = -6.0;
        track.lfos.add(phosphor_app::lfo::Lfo::new(Target::Instrument(0), 1));
        track.lfos.add(phosphor_app::lfo::Lfo::new(Target::Effect { slot: 0, param: 0 }, 2));
        assert!(app.do_save(&path.display().to_string()));

        let opened = app_open(&path);
        let track = opened.nav.tracks.iter().find(|t| !t.lfos.is_empty()).expect("the LFOs came back");
        assert_eq!(track.synth_params[0], 0.25, "the panel read the plugin's state over the setting");
        assert_eq!(track.fx_chain[0].params[0], -6.0, "the effect read the plugin's state over the setting");
        let sent = opened.drain_mixer_commands();
        let at = |found: &dyn Fn(&MixerCommand) -> bool| sent.iter().position(found).expect("not sent");
        let level = at(&|c| matches!(c, MixerCommand::SetParameter { param_index: 0, value, .. } if *value == 0.25));
        let gain_set = at(&|c| matches!(c, MixerCommand::SetFxParam { slot: 0, param: 0, value, .. } if *value == -6.0));
        let lfos: Vec<usize> = sent
            .iter()
            .enumerate()
            .filter(|(_, c)| matches!(c, MixerCommand::SetLfo { spec: Some(_), .. }))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(lfos.len(), 2, "both LFOs went to the engine");
        assert!(level < lfos[0] && gain_set < lfos[1], "an LFO started before its control was put back");
    }

    /// The panel names its LFO by the track's engine id: a track taken out
    /// from under it closes it rather than leaving it on whichever track
    /// slid into that row.
    #[test]
    fn the_panel_closes_when_its_track_goes() {
        let mut app = synth_on(P_CUTOFF);
        app.create_instrument_track(InstrumentType::Synth);
        app.nav.track_cursor = 0;
        app.nav.focus_pane(Pane::ClipView);
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::InstConfig;
        app.nav.clip_view.synth_param_cursor = P_CUTOFF;
        tilde(&mut app);
        tilde(&mut app);
        assert!(app.nav.lfo.open.is_some());
        // The second track gets an LFO in the same place, so a panel kept by
        // row would now show it.
        let other = app.nav.tracks.iter().rposition(|t| t.instrument_type == Some(InstrumentType::Synth)).unwrap();
        app.nav.tracks[other].lfos.add(phosphor_app::lfo::Lfo::new(Target::Instrument(P_CUTOFF), 3));
        app.remove_track(0);
        press(&mut app, KeyCode::Char('l'));
        assert!(app.nav.lfo.open.is_none(), "the panel outlived its track");
        assert!(!screen(&app, 100, 30).contains("-- LFO --"));
        assert_eq!(app.nav.tracks[0].lfos.get(0).map(|l| l.shape), Some(phosphor_app::lfo::Shape::Sine), "another track's LFO was turned");
    }

    /// A duplicated track's plugin is built from a state that may have been
    /// read mid-swing; the copy's control is put back on the setting, on
    /// screen and in the plugin, as an open does.
    #[test]
    fn a_duplicate_puts_its_lfo_controls_on_their_settings() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::plugins::Format;
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let gain = fixture_plugin_as(Format::Clap, phosphor_test_plugin::GAIN_ID, false);
        let outcome = app.nav.add_fx(FxType::Plugin(gain));
        app.apply_fx_add(outcome);
        let index = app.nav.track_cursor;
        let track = &mut app.nav.tracks[index];
        // The setting the LFO swings round, which the plugin — never having
        // run a block here — does not hold.
        track.fx_chain[0].params[0] = -6.0;
        let place = phosphor_app::lfo::Place::on(track, phosphor_app::lfo::Lfo::new(Target::Effect { slot: 0, param: 0 }, 2));
        track.lfos.add_place(place);
        let _ = app.drain_mixer_commands();
        app.duplicate_current_track();
        let copy = &app.nav.tracks[index + 1];
        assert_eq!(copy.fx_chain[0].params[0], -6.0, "the copy read the plugin's state over the setting");
        assert!(!copy.lfos.is_empty(), "the copy has no LFO");
        let sent = app.drain_mixer_commands();
        let set = sent.iter().position(|c| matches!(c, MixerCommand::SetFxParam { slot: 0, param: 0, value, .. } if *value == -6.0));
        let started = sent.iter().position(|c| matches!(c, MixerCommand::SetLfo { spec: Some(_), .. }));
        assert!(set.is_some() && set < started, "the copy's LFO started before its control was put back");
    }

    #[test]
    fn a_track_with_no_lfo_writes_nothing_new() {
        let mut app = synth_on(P_CUTOFF);
        app.nav.current_track_mut().unwrap().fx_chain = vec![FxInstance::new(FxType::Eq, phosphor_app::fx::default_params(FxType::Eq))];
        let session = phosphor_app::session::snapshot(&app.nav, &app.engine.transport);
        let text = phosphor_app::session::to_json(&session).unwrap();
        assert!(!text.contains("lfos"), "{text}");
    }

    /// The knob says it has an LFO, and — once the engine has said where —
    /// where the LFO has it now; the strip reads a moving pan where it is,
    /// and the setting while the cursor is on it.
    #[test]
    fn a_knob_with_an_lfo_shows_it_and_where_it_is() {
        use std::sync::atomic::Ordering::Relaxed;
        let mut app = synth_on(P_CUTOFF);
        tilde(&mut app);
        // The face names the knob that carries it too.
        assert!(screen(&app, 120, 40).contains("cutoff\u{223F}"), "the face does not mark the knob");
        // The panel's row draws where the LFO has the knob.
        app.nav.device_views.set_face(phosphor_app::device::FaceDevice::Synth, false);
        let shown = screen(&app, 120, 40);
        assert!(shown.contains("cutoff\u{223F}"), "{shown}");
        assert!(!shown.contains('\u{2592}'), "a marker before the engine said where:\n{shown}");
        let handle = app.nav.current_track().unwrap().handle.clone().unwrap();
        handle.lfo[0].store(0.95f32.to_bits(), Relaxed);
        assert!(screen(&app, 120, 40).contains('\u{2592}'), "no marker where the LFO has the knob");

        app.nav.focus_pane(Pane::Tracks);
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Pan;
        tilde(&mut app);
        handle.lfo[1].store(1.0f32.to_bits(), Relaxed);
        // Hard right, on the row, reads ` R>` (see `format::pan_cell`).
        assert!(!screen(&app, 120, 40).contains(" R>"), "the cursor on the pan reads the swing, not its setting");
        app.nav.track_element = TrackElement::Volume;
        assert!(screen(&app, 120, 40).contains(" R>"), "a moving pan reads where it is");
    }

    /// What playing an instrument a step at a time costs: a hosted plugin
    /// (the CLAP test sine) and a DX7 holding a chord, in 128-frame blocks,
    /// with and without an LFO on one of each one's controls. Run with
    /// `--release --ignored --nocapture`; prints microseconds a block.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn what_a_stepped_instrument_costs() {
        use crate::test_plugins::tests::fixture_plugin_as;
        use phosphor_app::lfo::{Lfo, LfoSpec, Taper};
        use phosphor_app::plugins::Format;
        use phosphor_core::engine::VuLevels;
        use phosphor_core::mixer::{clip_snapshot_channel, mixer_command_channel, Mixer};
        use phosphor_core::project::{TrackHandle, TrackKind};
        use phosphor_core::transport::Transport;
        use std::sync::Arc;
        const RATE: u32 = 48_000;
        const BLOCK: usize = 128;
        let sine = fixture_plugin_as(Format::Clap, phosphor_test_plugin::SINE_ID, true);
        let measure = |lfo: bool, which: &str| -> f64 {
            let (tx, rx) = mixer_command_channel();
            let (clip_tx, _clips) = clip_snapshot_channel();
            let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, BLOCK, 1);
            let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
            handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
            tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
            let instrument = match which {
                "plugin" => phosphor_app::plugins::build::instrument(sine, None).engine,
                _ => phosphor_app::instrument::build_plugin(InstrumentType::DX7),
            };
            tx.send(MixerCommand::SetInstrument { track_id: 0, instrument }).unwrap();
            if lfo {
                let target = Target::Instrument(if which == "plugin" { 0 } else { 3 });
                let spec = LfoSpec { lfo: Lfo::new(target, 1), base: 0.5, taper: Taper::Linear { min: 0.0, max: 1.0 } };
                tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: Some(spec) }).unwrap();
            }
            mixer.apply_pending();
            let transport = Transport::new(120.0);
            transport.play();
            let mut out = vec![0.0f32; BLOCK * 2];
            let chord: Vec<_> = [48u8, 52, 55, 59, 62, 67]
                .iter()
                .map(|&n| phosphor_midi::MidiMessage::from_bytes(&[0x90, n, 100]).unwrap())
                .collect();
            mixer.process(&mut out, &chord, &transport);
            let started = std::time::Instant::now();
            for _ in 0..4_000 {
                mixer.process(&mut out, &[], &transport);
                transport.advance(BLOCK as u32, RATE);
            }
            started.elapsed().as_secs_f64() * 1e6 / 4_000.0
        };
        for which in ["plugin", "dx7"] {
            let still = measure(false, which);
            let moving = measure(true, which);
            println!("{which}: {still:.1} us a block still, {moving:.1} us with an LFO ({:+.0}%)", (moving / still - 1.0) * 100.0);
        }
        phosphor_app::plugins::host::live::service();
    }

    #[test]
    fn the_panel_fits_the_smallest_screen() {
        let mut app = synth_on(P_CUTOFF);
        tilde(&mut app);
        tilde(&mut app);
        let shown = screen(&app, 60, 16);
        for word in ["-- LFO --", "\u{223F} cutoff", "shape", "sync", "rate", "depth", "phase"] {
            assert!(shown.contains(word), "{word} is not on a 60x16 screen:\n{shown}");
        }
    }
}
