//! Vintage Sampler 1, end to end: menu to mixer to loudspeaker, the panel
//! behind its slot, its keys, undo, and a session round trip.
//!
//! The converter is held to the study in `phosphor_dsp::fx::vintage_sampler`
//! and the adapter in `phosphor_app::fx::vintage_sampler`; what is under test
//! here is everything between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::FxType;
    use phosphor_core::fx::FxTarget;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::vintage_sampler::{
        PARAM_BANDWIDTH_HZ, PARAM_BRILLIANCE, PARAM_COUNT, PARAM_FILTER, PARAM_HISS_DBFS,
        PARAM_INPUT_DB, PARAM_MIX, PARAM_MONO, PARAM_OUTPUT_DB,
    };

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};

    /// Open the panel of `slot` on the current track, focused.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    /// **The menu adds one, between the dynamics and the tape**, working,
    /// and says where it went.
    #[test]
    fn the_menu_adds_a_vintage_sampler_between_the_comp_and_the_tape() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Compressor);
        rig.add_fx(track, FxType::Tape);
        let _ = rig.app.drain_mixer_commands();

        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor =
            FxType::ALL.iter().position(|f| *f == FxType::VintageSampler).expect("in the menu");
        rig.app.fx_menu_choose();

        let chain = &rig.app.nav.tracks[track].fx_chain;
        let kinds: Vec<FxType> = chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Compressor, FxType::VintageSampler, FxType::Tape]);
        assert_eq!(chain[1].params.len(), PARAM_COUNT);
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("vintage sampler 1 added at slot 2"), "the status bar said {status:?}");
        let commands = rig.app.drain_mixer_commands();
        assert!(
            commands.iter().any(|c| matches!(
                c,
                MixerCommand::InstallFx { target: FxTarget::Track(0), slot: 1, effect }
                    if effect.name() == "vintage-sampler-1"
            )),
            "the sampler never reached the mixer"
        );
    }

    /// **A tone through it comes back through the converter**: at a 3 kHz
    /// bandwidth the clock is 7.5 kHz, and a 1 kHz tone arrives with its
    /// image at 6.5 kHz beside it — which only a sample clock makes.
    #[test]
    fn a_tone_through_it_comes_back_through_the_converter() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();

        let mut wet = Rig::with_tone();
        let track = wet.app.nav.track_cursor;
        let slot = wet.add_fx(track, FxType::VintageSampler);
        wet.app.set_fx_param(track, slot, PARAM_BANDWIDTH_HZ, 3_000.0);
        let sampled = wet.full_render();

        let level = 20.0 * (bin(&sampled, 1_000.0) / bin(&bare, 1_000.0)).log10();
        assert!(level.abs() < 1.5, "the tone moved by {level:+.2} dB");
        let image = 20.0 * (bin(&sampled, 6_500.0) / bin(&sampled, 1_000.0)).log10();
        let none = 20.0 * (bin(&bare, 6_500.0) / bin(&bare, 1_000.0)).log10();
        assert!(image > -70.0 && none < -100.0, "no image at the clock: {image:.1} dB (dry {none:.1})");
    }

    /// **A session brings it back, every control of it**, and two loads of
    /// the file render the same samples — hiss and all.
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-vintage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vintage.phos").to_string_lossy().to_string();

        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::VintageSampler);
        let moved = [
            (PARAM_INPUT_DB, 7.5),
            (PARAM_BANDWIDTH_HZ, 7_500.0),
            (PARAM_FILTER, 61.0),
            (PARAM_BRILLIANCE, -15.0),
            (PARAM_HISS_DBFS, -72.0),
            (PARAM_MONO, 1.0),
            (PARAM_OUTPUT_DB, -2.5),
            (PARAM_MIX, 80.0),
        ];
        assert_eq!(moved.len(), PARAM_COUNT, "a control was left out of the round trip");
        for (index, value) in moved {
            saving.app.set_fx_param(track, slot, index, value);
        }
        saving.app.do_save(&path);

        let load = || {
            let mut rig = Rig::new();
            rig.app.do_load(&path);
            let track = rig.app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).expect("a track");
            let id = rig.app.nav.tracks[track].mixer_id.expect("an id");
            let _ = rig.app.engine.shared.mixer_command_tx.send(MixerCommand::SetInstrument {
                track_id: id,
                instrument: Box::new(Tone::new(1_000.0)),
            });
            (rig, track)
        };
        let (mut first, track) = load();
        let chain = &first.app.nav.tracks[track].fx_chain;
        assert_eq!(chain.len(), 1, "the chain did not come back");
        assert_eq!(chain[0].fx_type, FxType::VintageSampler);
        for (index, value) in moved {
            assert_eq!(chain[0].params[index], value, "index {index}");
        }
        let rendered = first.full_render();
        let (mut again, _) = load();
        assert_bit_identical(&again.full_render(), &rendered, "two loads of one session");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// **The panel says what every knob means** — the clock beside the
    /// bandwidth, the filter `open` past the band, the hiss in dBFS — and
    /// still names itself and its clock in the smallest terminal.
    #[test]
    fn the_panel_draws_what_its_controls_mean() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::VintageSampler);
        open_panel(&mut rig, slot);

        let text = screen(&rig.app, 140, 44);
        for expected in [
            "vs1", "12-bit", "input", "bw", "filter", "brill", "hiss", "mono", "output", "mix",
            "10.0k \u{00b7} 25k clock", "99 \u{00b7} open", "0 \u{00b7} flat", "-80 dBFS", "+0.0 dB", "100%",
        ] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }

        rig.app.set_fx_param(track, slot, PARAM_BANDWIDTH_HZ, 7_500.0);
        rig.app.set_fx_param(track, slot, PARAM_FILTER, 40.0);
        rig.app.set_fx_param(track, slot, PARAM_HISS_DBFS, -90.0);
        let text = screen(&rig.app, 140, 44);
        for expected in ["7.5k \u{00b7} 18.8k clock", "40 \u{00b7} 1.1k", "off"] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }

        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("vs1") && small.contains("18.8k clock"), "60×16:\n{small}");
    }

    /// **The keys turn it, and `u` takes the turn back.** `l` moves the
    /// input half a decibel, `L` the bandwidth a kilohertz, the mono switch
    /// turns on to the right and off to the left, and undo restores what was
    /// there on both sides of the audio thread.
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::VintageSampler);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();

        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_INPUT_DB], 0.5);
        press(&mut rig.app, KeyCode::Char('j'));
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_BANDWIDTH_HZ], 11_000.0);
        for _ in 0..30 {
            press(&mut rig.app, KeyCode::Char('L'));
        }
        assert_eq!(params(&rig)[PARAM_BANDWIDTH_HZ], 19_200.0, "the bandwidth ran off its travel");

        rig.app.nav.clip_view.fx.band = PARAM_MONO;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_MONO], 1.0);
        press(&mut rig.app, KeyCode::Char('h'));
        assert_eq!(params(&rig)[PARAM_MONO], 0.0);

        let _ = rig.app.drain_mixer_commands();
        rig.app.perform_undo();
        let after = params(&rig);
        assert_eq!(after[PARAM_BANDWIDTH_HZ], 10_000.0, "undo left the bandwidth at {}", after[PARAM_BANDWIDTH_HZ]);
        assert_eq!(after[PARAM_INPUT_DB], 0.0);
        let commands = rig.app.drain_mixer_commands();
        assert!(!commands.is_empty(), "undo never told the audio thread");
        rig.app.perform_redo();
        assert_eq!(params(&rig)[PARAM_BANDWIDTH_HZ], 19_200.0, "redo did not bring the turn back");
    }
}
