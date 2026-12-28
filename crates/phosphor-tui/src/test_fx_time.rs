//! Time Processor 1, end to end: menu to mixer to loudspeaker, the panel
//! behind its slot, its keys, a sound's recall, undo, and a session round
//! trip.
//!
//! The lines are held to the plan's measurements in
//! `phosphor_dsp::fx::time_processor` and the adapter in
//! `phosphor_app::fx::time_processor`; what is under test here is
//! everything between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::FxType;
    use phosphor_core::fx::FxTarget;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::time_processor::{
        default_natural_params, recall, PARAM_COUNT, PARAM_DELAY_A, PARAM_DELAY_B, PARAM_DEPTH_A, PARAM_DEPTH_B,
        PARAM_FEEDBACK, PARAM_MIX, PARAM_PHASE_B, PARAM_RATE, PARAM_SOUND, PARAM_SPREAD, PARAM_SYNC,
    };

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};

    /// Open the panel of `slot` on the current track, focused.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    /// **The menu adds one, between the tape and the delay**, working, and
    /// says where it went.
    #[test]
    fn the_menu_adds_a_time_processor_between_the_tape_and_the_delay() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Tape);
        rig.add_fx(track, FxType::Delay);
        let _ = rig.app.drain_mixer_commands();

        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::TimeProcessor).expect("in the menu");
        rig.app.fx_menu_choose();

        let chain = &rig.app.nav.tracks[track].fx_chain;
        let kinds: Vec<FxType> = chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Tape, FxType::TimeProcessor, FxType::Delay]);
        assert_eq!(chain[1].params.len(), PARAM_COUNT);
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("time processor 1 added at slot 2"), "the status bar said {status:?}");
        let commands = rig.app.drain_mixer_commands();
        assert!(
            commands.iter().any(|c| matches!(
                c,
                MixerCommand::InstallFx { target: FxTarget::Track(0), slot: 1, effect } if effect.name() == "time-processor-1"
            )),
            "the processor never reached the mixer"
        );
    }

    /// **A tone through it comes back at its own level**: still lines, wet
    /// only — and with a sweep on, the same tone carries the sweep's pitch
    /// sidebands, which only a moving delay makes.
    #[test]
    fn a_tone_through_it_comes_back_and_moves() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();

        let mut still = Rig::with_tone();
        let track = still.app.nav.track_cursor;
        let slot = still.add_fx(track, FxType::TimeProcessor);
        for (param, value) in [(PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_DELAY_B, 7.0), (PARAM_MIX, 100.0)] {
            still.app.set_fx_param(track, slot, param, value);
        }
        let held = still.full_render();
        let level = 20.0 * (bin(&held, 1_000.0) / bin(&bare, 1_000.0)).log10();
        assert!(level.abs() < 0.5, "the tone moved by {level:+.2} dB");

        let mut moving = Rig::with_tone();
        let track = moving.app.nav.track_cursor;
        let slot = moving.add_fx(track, FxType::TimeProcessor);
        for (param, value) in [(PARAM_DEPTH_A, 40.0), (PARAM_RATE, 5.0), (PARAM_MIX, 100.0)] {
            moving.app.set_fx_param(track, slot, param, value);
        }
        let swept = moving.full_render();
        let moved = 20.0 * (bin(&swept, 1_000.0) / bin(&bare, 1_000.0)).log10();
        assert!(moved < -1.0, "a sweep left the tone where it was: {moved:+.2} dB");
    }

    /// **A session brings it back, every control of it**, and two loads of
    /// the file render the same samples — hiss, sweep and all.
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-time-processor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("time.phos").to_string_lossy().to_string();

        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::TimeProcessor);
        let mut moved = default_natural_params().to_vec();
        recall(13, &mut moved);
        moved[PARAM_SYNC] = 1.0;
        moved[PARAM_FEEDBACK] = 72.0;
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
        assert_eq!(chain[0].fx_type, FxType::TimeProcessor);
        assert_eq!(chain[0].params, moved);
        let rendered = first.full_render();
        let (mut again, _) = load();
        assert_bit_identical(&again.full_render(), &rendered, "two loads of one session");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The panel says what every knob means** — the sound, the clock
    /// beside each delay, the range each depth sweeps, the through-zero
    /// warning — and still names itself in the smallest terminal.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::TimeProcessor);
        open_panel(&mut rig, slot);

        let text = screen(&rig.app, 140, 44);
        for expected in [
            "TIME PROCESSOR 1", "CHORUS", "LINE A", "LINE B", "SWEEP", "ROUTING", "OUTPUT", "7.0ms", "11.0ms", "15%",
            "0.35Hz", "delay", "depth", "rate", "feedbk", "spread", "mix", "input", "output", "phase  normal",
            "sweep  invert", "wave   triangle", "sync   off", "route  parallel", "head", "sound chorus",
        ] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }

        for (param, value) in [(PARAM_DELAY_B, 7.0), (PARAM_DEPTH_A, 0.0), (PARAM_DEPTH_B, 0.0), (PARAM_PHASE_B, 1.0), (PARAM_SPREAD, 0.0), (PARAM_MIX, 100.0)] {
            rig.app.set_fx_param(track, slot, param, value);
        }
        let text = screen(&rig.app, 140, 44);
        assert!(text.contains("A and B cancel"), "the null went unexplained:\n{text}");
        assert!(text.contains("chorus \u{00b7}edited"), "the edited sound reads as the factory one:\n{text}");

        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("tp1") && small.contains("sound"), "60×16:\n{small}");
    }

    /// **A sound recalled is no hand on a knob**: the controls it moves
    /// that automation lanes play stay their lanes'.
    #[test]
    fn a_recalled_sound_leaves_its_lanes_playing() {
        use phosphor_app::envelope::{self, Param};
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::TimeProcessor);
        open_panel(&mut rig, slot);
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        let moved: Vec<usize> = (0..PARAM_COUNT)
            .filter(|&i| want[i] != default_natural_params()[i])
            .filter(|&i| envelope::taper(&rig.app.nav.tracks[track], Param::Control(phosphor_app::lfo::Target::Effect { slot, param: i })).is_ok())
            .collect();
        assert!(!moved.is_empty(), "the sound moves no knob a lane can carry");
        for &i in &moved {
            let param = Param::Control(phosphor_app::lfo::Target::Effect { slot, param: i });
            let at = envelope::show_param(&mut rig.app.nav.tracks[track], param).unwrap();
            rig.app.nav.tracks[track].automation.get_mut(at).unwrap().write(0, 0.5);
        }
        rig.app.follow_automation();
        press(&mut rig.app, KeyCode::Char('l'));
        rig.app.follow_automation();
        assert_eq!(rig.app.nav.tracks[track].fx_chain[slot].params, want, "the sound was not recalled");
        assert!(rig.app.nav.tracks[track].automation.iter().all(|l| !l.overridden), "the recall overrode a lane");
    }

    /// **The keys turn it, a sound recalls, a greyed row says why, and `u`
    /// takes it all back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::TimeProcessor);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();

        // The sound row recalls as it lands.
        press(&mut rig.app, KeyCode::Char('l'));
        let p = params(&rig);
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        assert_eq!(p, want, "double track was not recalled whole");
        assert!(rig.app.live_status().unwrap_or_default().contains("double track"));

        // Delay A on its clean steps; ten at a time with a stride.
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_DELAY_A], 37.0);

        // Rate refuses while synced, and says why.
        rig.app.set_fx_param(track, slot, PARAM_SYNC, 1.0);
        rig.app.nav.clip_view.fx.band = PARAM_RATE;
        let before = params(&rig)[PARAM_RATE];
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_RATE], before);
        assert!(rig.app.live_status().unwrap_or_default().contains("sync off"), "no reason given");

        let _ = rig.app.drain_mixer_commands();
        rig.app.perform_undo();
        rig.app.perform_undo();
        rig.app.perform_undo();
        let after = params(&rig);
        assert_eq!(after[PARAM_SOUND], 0.0, "undo left the sound at {}", after[PARAM_SOUND]);
        assert_eq!(after, default_natural_params().to_vec(), "undo did not bring the factory sound back");
        assert!(!rig.app.drain_mixer_commands().is_empty(), "undo never told the audio thread");
    }
}
