//! Pitch Shifter 1, end to end: menu to mixer to loudspeaker, the mix kept
//! in time around its delay, the panel behind its slot, its keys, a
//! sound's recall, undo, and a session round trip.
//!
//! The engines are held to the plan's measurements in
//! `phosphor_dsp::fx::pitch` and the adapter in `phosphor_app::fx::pitch`;
//! what is under test here is everything between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::FxType;
    use phosphor_core::fx::FxTarget;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::pitch::{
        default_natural_params, mode_latency, recall, Mode, PARAM_COUNT, PARAM_FEEDBACK, PARAM_MIX, PARAM_MODE, PARAM_SEMI,
        PARAM_SOUND,
    };

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};

    /// Open the panel of `slot` on the current track, focused.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    /// **The menu adds one, between the time processor and the delay**,
    /// working, and says where it went and the delay it adds.
    #[test]
    fn the_menu_adds_a_pitch_shifter_after_the_time_processor() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::TimeProcessor);
        rig.add_fx(track, FxType::Delay);
        let _ = rig.app.drain_mixer_commands();

        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::PitchShifter).expect("in the menu");
        rig.app.fx_menu_choose();

        let chain = &rig.app.nav.tracks[track].fx_chain;
        let kinds: Vec<FxType> = chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::TimeProcessor, FxType::PitchShifter, FxType::Delay]);
        assert_eq!(chain[1].params.len(), PARAM_COUNT);
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("pitch shifter 1 added at slot 2") && status.contains("ms delay"), "the status bar said {status:?}");
        let commands = rig.app.drain_mixer_commands();
        assert!(
            commands.iter().any(|c| matches!(
                c,
                MixerCommand::InstallFx { target: FxTarget::Track(0), slot: 1, effect } if effect.name() == "pitch-shifter-1"
            )),
            "the shifter never reached the mixer"
        );
    }

    /// **A tone an octave up comes out an octave up**, at its own level, and
    /// the mix is kept in time around it: the next frame plans the
    /// compensation, bypassed or not, and a mode change carries the new plan
    /// with it.
    #[test]
    fn a_tone_an_octave_up_and_the_mix_kept_in_time() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();

        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::PitchShifter);
        rig.app.set_fx_param(track, slot, PARAM_SEMI, 12.0);
        let shifted = rig.full_render();
        let up = 20.0 * (bin(&shifted, 2_000.0) / bin(&bare, 1_000.0)).log10();
        let left = 20.0 * (bin(&shifted, 1_000.0) / bin(&bare, 1_000.0)).log10();
        assert!(up.abs() < 1.0, "the octave up came out {up:+.2} dB from the tone");
        assert!(left < -40.0, "the tone itself is still there at {left:+.1} dB");

        let rate = rig.app.nav.sample_rate;
        let total = |rig: &mut Rig| {
            rig.app.sync_compensation();
            rig.app.drain_mixer_commands().iter().find_map(|c| match c {
                MixerCommand::SetCompensation(plan) => Some(plan.total),
                _ => None,
            })
        };
        let tape = mode_latency(Mode::Tape, f64::from(rate));
        assert_eq!(total(&mut rig), Some(tape), "the mix was not held back for tape");
        assert_eq!(rig.app.nav.audio_setup.plugin_delay, tape);
        rig.app.toggle_fx_bypass(slot);
        assert_eq!(total(&mut rig), None, "bypassed, it moved the mix in time");
        // A mode change carries its own plan, in the one command, so the
        // shifter and the lines held back for it move on the same frame;
        // the next frame then has nothing left to send. The lines already
        // keep room for clean, so it carries the new delays alone, and no
        // line is made for a turn of the mode.
        rig.app.set_fx_param(track, slot, PARAM_MODE, 2.0);
        let carried = rig.app.drain_mixer_commands().iter().find_map(|c| match c {
            MixerCommand::SetFxParamRetimed { param: PARAM_MODE, plan, .. } => {
                Some((plan.total(), matches!(plan, phosphor_core::mixer::Replan::Delays(_))))
            }
            _ => None,
        });
        assert_eq!(carried, Some((mode_latency(Mode::Clean, f64::from(rate)), true)), "a mode change did not carry its delays alone");
        assert_eq!(total(&mut rig), None, "the plan was sent twice");
    }

    /// **On the master, turned while it plays, the whole mix moves and
    /// stays moved**, in every mode: the menu puts it on the master, the
    /// panel's own door carries each turn of the semitones to the running
    /// mixer, and the tone comes out a fourth up, then an octave down,
    /// with nothing of its own pitch left — the live path, block by block
    /// as the audio callback runs it, not a render.
    #[test]
    fn on_the_master_a_turn_while_playing_moves_the_whole_mix() {
        for mode in 0..3 {
            let mut rig = Rig::with_tone();
            let master = rig.app.nav.tracks.iter().position(|t| t.is_master()).expect("a master");
            let slot = rig.add_fx(master, FxType::PitchShifter);
            assert_eq!(rig.app.nav.tracks[master].fx_target(), Some(FxTarget::Master));
            rig.app.set_fx_param(master, slot, PARAM_MODE, mode as f32);
            let bare = rig.full_render();
            for semi in [5.0f32, -12.0] {
                rig.app.set_fx_param(master, slot, PARAM_SEMI, semi);
                // Through the glide and the mode's latency, then twice over
                // to prove it holds.
                let _ = rig.render(400);
                for _ in 0..2 {
                    let out = rig.render(600);
                    let want = 1_000.0 * (f64::from(semi) / 12.0).exp2();
                    let moved = 20.0 * (bin(&out, want) / bin(&bare, 1_000.0)).log10();
                    let left = 20.0 * (bin(&out, 1_000.0) / bin(&bare, 1_000.0)).log10();
                    assert!(moved.abs() < 1.0, "mode {mode}, {semi:+} st: the shifted tone came out {moved:+.2} dB");
                    assert!(left < -30.0, "mode {mode}, {semi:+} st: the tone's own pitch is still there at {left:+.1} dB");
                }
            }
        }
    }

    /// **On a track being played, a slow mode says how late it is** and
    /// points to the harmonizer, the one quick enough to play through;
    /// the harmonizer itself just says its delay.
    #[test]
    fn a_slow_mode_on_a_played_track_says_how_late() {
        use std::sync::atomic::Ordering;
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let handle = rig.app.nav.tracks[track].handle.clone().expect("a live track");
        handle.config.armed.store(true, Ordering::Relaxed);
        handle.config.midi_active.store(true, Ordering::Relaxed);
        let slot = rig.add_fx(track, FxType::PitchShifter);
        open_panel(&mut rig, slot);
        rig.app.nav.clip_view.fx.band = PARAM_MODE;
        let said = |rig: &Rig| rig.app.live_status().unwrap_or_default().to_string();
        press(&mut rig.app, KeyCode::Char('l'));
        assert!(said(&rig).starts_with("mode harmonizer"), "the harmonizer warned: {}", said(&rig));
        press(&mut rig.app, KeyCode::Char('l'));
        assert!(said(&rig).starts_with("clean lags") && said(&rig).ends_with("harmonizer is 15 ms"), "clean said {}", said(&rig));
        press(&mut rig.app, KeyCode::Char('h'));
        press(&mut rig.app, KeyCode::Char('h'));
        assert!(said(&rig).starts_with("tape lags") && said(&rig).contains("ms live"), "tape said {}", said(&rig));
        assert!(screen(&rig.app, 60, 16).contains(&said(&rig)), "the warning does not fit 60 columns");
    }

    /// **A session brings it back, every control of it**, and two loads of
    /// the file render the same samples.
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-pitch-shifter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pitch.phos").to_string_lossy().to_string();

        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::PitchShifter);
        let mut moved = default_natural_params().to_vec();
        recall(10, &mut moved);
        moved[PARAM_FEEDBACK] = 55.0;
        for (index, &value) in moved.iter().enumerate() {
            saving.app.set_fx_param(track, slot, index, value);
        }
        saving.app.do_save(&path);

        let load = || {
            let mut rig = Rig::new();
            rig.app.do_load(&path);
            let track = rig.app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).expect("a track");
            let id = rig.app.nav.tracks[track].mixer_id.expect("an id");
            let _ = rig.app.engine.shared.mixer_command_tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(Tone::new(1_000.0)) });
            (rig, track)
        };
        let (mut first, track) = load();
        let chain = &first.app.nav.tracks[track].fx_chain;
        assert_eq!(chain.len(), 1, "the chain did not come back");
        assert_eq!(chain[0].fx_type, FxType::PitchShifter);
        assert_eq!(chain[0].params, moved);
        let rendered = first.full_render();
        let (mut again, _) = load();
        assert_bit_identical(&again.full_render(), &rendered, "two loads of one session");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The panel says what the shift does** — the sound, the mode, the
    /// interval or the key it lands in, the delay the mode adds — and
    /// still names itself in the smallest terminal.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::PitchShifter);
        open_panel(&mut rig, slot);

        let text = screen(&rig.app, 140, 44);
        for expected in [
            "PITCH SHIFTER 1", "PLAIN", "TAPE", "PITCH", "HARMONIZER", "OUTPUT", "semi", "cents", "glide", "formnt", "feedbk",
            "delay", "detune", "mix", "ms delay", "unison", "-12", "+12",
        ] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        rig.app.set_fx_param(track, slot, PARAM_SEMI, 7.0);
        rig.app.set_fx_param(track, slot, PARAM_MIX, 50.0);
        let text = screen(&rig.app, 140, 44);
        assert!(text.contains("+7 st") && text.contains("fifth up"), "the interval went unnamed:\n{text}");
        assert!(text.contains("\u{00b7}edited"), "the edited sound reads as the factory one:\n{text}");

        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("pit") && small.contains("sound"), "60×16:\n{small}");
    }

    /// **The keys turn it, a sound recalls, an octave is a stride, a greyed
    /// row says why, a mode change says its delay, and `u` takes it all
    /// back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::PitchShifter);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();

        // The sound row recalls as it lands.
        press(&mut rig.app, KeyCode::Char('l'));
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        assert_eq!(params(&rig), want, "key up was not recalled whole");
        assert!(rig.app.live_status().unwrap_or_default().contains("key up"));

        // Down to semi: H is an octave down.
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('H'));
        assert_eq!(params(&rig)[PARAM_SEMI], -11.0, "H was not an octave");

        // Feedback is the harmonizer's: refused in tape, with the reason.
        rig.app.nav.clip_view.fx.band = PARAM_FEEDBACK;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_FEEDBACK], 0.0);
        assert!(rig.app.live_status().unwrap_or_default().contains("mode harmonizer"), "no reason given");

        // A mode change says the delay it brings.
        rig.app.nav.clip_view.fx.band = PARAM_MODE;
        press(&mut rig.app, KeyCode::Char('l'));
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("mode harmonizer") && status.contains("ms delay"), "the mode change said {status:?}");

        let _ = rig.app.drain_mixer_commands();
        for _ in 0..4 {
            rig.app.perform_undo();
        }
        let after = params(&rig);
        assert_eq!(after[PARAM_SOUND], 0.0, "undo left the sound at {}", after[PARAM_SOUND]);
        assert_eq!(after, default_natural_params().to_vec(), "undo did not bring the factory setting back");
        assert!(!rig.app.drain_mixer_commands().is_empty(), "undo never told the audio thread");
    }
}
