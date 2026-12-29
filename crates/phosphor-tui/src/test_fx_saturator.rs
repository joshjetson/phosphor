//! The saturator, end to end: menu to mixer to loudspeaker, the panel
//! behind its slot, its keys, a sound's recall, undo, and a session round
//! trip. Its curves, its aliasing and its gain are measured in
//! `phosphor_dsp::fx::saturator`; what is under test here is everything
//! between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::FxType;
    use phosphor_core::fx::FxTarget;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::saturator::{default_natural_params, recall, PARAM_BITS, PARAM_COUNT, PARAM_DRIVE, PARAM_MODE, SOUNDS};

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};

    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1.0e-12).log10()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / x.len().max(1) as f64).sqrt()
    }

    /// **The menu adds one, after the compressor and before the tape.**
    #[test]
    fn the_menu_adds_a_saturator_after_the_compressor() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Compressor);
        rig.add_fx(track, FxType::Tape);
        let _ = rig.app.drain_mixer_commands();
        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::Saturator).expect("in the menu");
        rig.app.fx_menu_choose();
        let kinds: Vec<FxType> = rig.app.nav.tracks[track].fx_chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Compressor, FxType::Saturator, FxType::Tape]);
        assert_eq!(rig.app.nav.tracks[track].fx_chain[1].params.len(), PARAM_COUNT);
        let commands = rig.app.drain_mixer_commands();
        assert!(commands.iter().any(|c| matches!(
            c,
            MixerCommand::InstallFx { target: FxTarget::Track(0), slot: 1, effect } if effect.name() == "saturator"
        )));
    }

    /// **Driven, it keeps the loudness and adds harmonics**: the tone's
    /// level within a decibel of the dry at 24 dB of drive, its third
    /// harmonic far up from nothing.
    #[test]
    fn driven_it_keeps_the_loudness_and_bends_the_tone() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Saturator);
        rig.app.set_fx_param(track, slot, PARAM_MODE, 2.0);
        rig.app.set_fx_param(track, slot, PARAM_DRIVE, 24.0);
        let _ = rig.render(4_000);
        let wet = rig.full_render();
        let level = db(rms(&wet) / rms(&bare));
        let third = db(bin(&wet, 3_000.0) / bin(&wet, 1_000.0));
        println!("transistor at 24 dB: {level:+.2} dB against the dry, third harmonic {third:.1} dBc");
        assert!(level.abs() < 1.0, "the drive moved the loudness {level:+.2} dB");
        assert!(third > -30.0, "no harmonics: {third:.1} dBc");
    }

    /// **Bypassed, it is the dry track to the bit**, held back by the
    /// delay it declares: a bypass never moves the track in time.
    #[test]
    fn a_bypassed_saturator_is_the_dry_track() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Saturator);
        rig.app.toggle_fx_bypass(slot);
        // Interleaved: two samples a frame.
        let late = phosphor_dsp::fx::saturator::LATENCY * 2;
        let held = rig.full_render();
        assert_bit_identical(&held[late..], &bare[..bare.len() - late], "a bypassed saturator");
    }

    /// **A session brings it back, every control**, and two loads render
    /// the same samples.
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-saturator-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("saturator.phos").to_string_lossy().to_string();
        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::Saturator);
        let mut moved = default_natural_params().to_vec();
        recall(8, &mut moved);
        moved[PARAM_BITS] = 9.5;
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
        assert_eq!(first.app.nav.tracks[track].fx_chain[0].fx_type, FxType::Saturator);
        assert_eq!(first.app.nav.tracks[track].fx_chain[0].params, moved);
        let rendered = first.full_render();
        let (mut again, _) = load();
        assert_bit_identical(&again.full_render(), &rendered, "two loads of one session");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The panel says what every knob means**, and still names itself in
    /// the smallest terminal.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Saturator);
        open_panel(&mut rig, slot);
        let text = screen(&rig.app, 140, 44);
        for expected in ["SATURATOR", "TUBE GLOW", "DRIVE", "CRUSH", "OUTPUT", "drive", "bias", "tone", "bits", "rate", "mode   tube", "auto   on", "heat", "+6.0"] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("sat") && small.contains("sound"), "60×16:\n{small}");
    }

    /// **The keys turn it, a sound recalls, and `u` takes it all back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Saturator);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();
        press(&mut rig.app, KeyCode::Char('l'));
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        assert_eq!(params(&rig), want, "warm tape was not recalled whole");
        assert!(rig.app.live_status().unwrap_or_default().contains(SOUNDS[1].name));
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_DRIVE], 12.0);
        rig.app.nav.clip_view.fx.band = PARAM_BITS;
        press(&mut rig.app, KeyCode::Char('h'));
        assert_eq!(params(&rig)[PARAM_BITS], 23.0, "the bits came down a bit");
        rig.app.perform_undo();
        rig.app.perform_undo();
        rig.app.perform_undo();
        assert_eq!(params(&rig), default_natural_params().to_vec());
    }
}
