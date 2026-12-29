//! The filter, end to end: menu to mixer to loudspeaker, the panel behind
//! its slot, its keys, a sound's recall, the key its envelope follows,
//! undo, and a session round trip.
//!
//! The filter is held to its measurements in `phosphor_dsp::fx::filter`
//! and the adapter in `phosphor_app::fx::filter`; what is under test here
//! is everything between, on the tape's rig.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::sidechain::KeyAt;
    use phosphor_app::state::{FxType, InstrumentType};
    use phosphor_core::fx::FxTarget;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_dsp::fx::filter::{
        default_natural_params, recall, PARAM_COUNT, PARAM_CUTOFF, PARAM_ENV_AMOUNT, PARAM_RATE, PARAM_SOUND, PARAM_SYNC,
        PARAM_TYPE, SOUNDS,
    };

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig, Tone};
    use crate::ui::fx::FILTER_ROW_KEY;

    /// Open the panel of `slot` on the current track, focused.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.nav.clip_view.fx.open(slot);
        rig.app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        rig.app.nav.clip_view.focus = crate::state::ClipViewFocus::PianoRoll;
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    fn db(x: f64) -> f64 {
        20.0 * x.max(1.0e-12).log10()
    }

    /// **The menu adds one, after the tape and before the time
    /// processor**, working, and says where it went.
    #[test]
    fn the_menu_adds_a_filter_between_the_tape_and_the_time_processor() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        rig.add_fx(track, FxType::Tape);
        rig.add_fx(track, FxType::TimeProcessor);
        let _ = rig.app.drain_mixer_commands();

        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::Filter).expect("in the menu");
        rig.app.fx_menu_choose();

        let chain = &rig.app.nav.tracks[track].fx_chain;
        let kinds: Vec<FxType> = chain.iter().map(|s| s.fx_type).collect();
        assert_eq!(kinds, [FxType::Tape, FxType::Filter, FxType::TimeProcessor]);
        assert_eq!(chain[1].params.len(), PARAM_COUNT);
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("filter added at slot 2"), "the status bar said {status:?}");
        let commands = rig.app.drain_mixer_commands();
        assert!(
            commands.iter().any(|c| matches!(
                c,
                MixerCommand::InstallFx { target: FxTarget::Track(0), slot: 1, effect } if effect.name() == "filter"
            )),
            "the filter never reached the mixer"
        );
    }

    /// **It starts open, and cuts when turned down**: the tone comes back
    /// at its own level through the factory filter, and a 24 dB low-pass at
    /// 250 Hz takes the 1 kHz tone down by two octaves' worth.
    #[test]
    fn it_starts_open_and_cuts_when_turned_down() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();

        let mut open = Rig::with_tone();
        let track = open.app.nav.track_cursor;
        open.add_fx(track, FxType::Filter);
        let level = db(bin(&open.full_render(), 1_000.0) / bin(&bare, 1_000.0));
        assert!(level.abs() < 0.05, "the open filter moved the tone by {level:+.3} dB");

        let mut shut = Rig::with_tone();
        let track = shut.app.nav.track_cursor;
        let slot = shut.add_fx(track, FxType::Filter);
        shut.app.set_fx_param(track, slot, PARAM_CUTOFF, 250.0);
        let cut = db(bin(&shut.full_render(), 1_000.0) / bin(&bare, 1_000.0));
        assert!(cut < -40.0, "two octaves above a 24 dB corner the tone is only {cut:+.1} dB");
    }

    /// **Bypassed, it is the dry track to the bit.**
    #[test]
    fn a_bypassed_filter_is_the_dry_track() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Filter);
        rig.app.set_fx_param(track, slot, PARAM_CUTOFF, 300.0);
        rig.app.toggle_fx_bypass(slot);
        assert_bit_identical(&rig.full_render(), &bare, "a bypassed filter");
    }

    /// **The envelope follows the key when there is one.** Set to close as
    /// the sound gets louder, the filter shuts on its own loud tone; keyed
    /// to a silent track, it stays open.
    #[test]
    fn the_envelope_follows_the_key() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let level_with = |keyed: bool| {
            let mut rig = Rig::with_tone();
            let track = rig.app.nav.track_cursor;
            rig.app.create_instrument_track(InstrumentType::Synth);
            let quiet = rig.app.nav.track_cursor;
            let quiet_id = rig.app.nav.tracks[quiet].mixer_id.expect("an id");
            rig.app.nav.track_cursor = track;
            let slot = rig.add_fx(track, FxType::Filter);
            rig.app.set_fx_param(track, slot, PARAM_ENV_AMOUNT, -8.0);
            if keyed {
                rig.app.set_key(KeyAt { track, slot }, Some(quiet_id), None);
            }
            db(bin(&rig.full_render(), 1_000.0) / bin(&bare, 1_000.0))
        };
        let (own, keyed) = (level_with(false), level_with(true));
        println!("closing envelope: own tone {own:+.1} dB, keyed to silence {keyed:+.1} dB");
        assert!(own < -30.0, "its own tone did not close it: {own:+.1} dB");
        assert!(keyed.abs() < 0.1, "a silent key still closed it: {keyed:+.1} dB");
    }

    /// **A session brings it back, every control and the key**, and two
    /// loads of the file render the same samples.
    #[test]
    fn a_session_restores_every_control() {
        let dir = std::env::temp_dir().join(format!("phosphor-filter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("filter.phos").to_string_lossy().to_string();

        let mut saving = Rig::with_tone();
        let track = saving.app.nav.track_cursor;
        let slot = saving.add_fx(track, FxType::Filter);
        let mut moved = default_natural_params().to_vec();
        recall(2, &mut moved);
        moved[PARAM_CUTOFF] = 640.0;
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
        assert_eq!(chain[0].fx_type, FxType::Filter);
        assert_eq!(chain[0].params, moved);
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
        let slot = rig.add_fx(track, FxType::Filter);
        open_panel(&mut rig, slot);

        let text = screen(&rig.app, 140, 44);
        for expected in [
            "FILTER", "OPEN", "LFO", "ENVELOPE", "OUTPUT", "cutoff", "res", "drive", "amount", "rate", "phase", "attack",
            "releas", "mix", "output", "type   lp 24", "wave   sine", "sync   off", "key    this track", "20k", "key: this track",
        ] {
            assert!(text.contains(expected), "the panel is missing `{expected}`:\n{text}");
        }
        rig.app.set_fx_param(track, slot, phosphor_dsp::fx::filter::PARAM_RESONANCE, 97.0);
        rig.app.nav.clip_view.fx.band = phosphor_dsp::fx::filter::PARAM_RESONANCE;
        let text = screen(&rig.app, 140, 44);
        assert!(text.contains("res 97% \u{00b7} rings"), "self-oscillation went unsaid:\n{text}");
        assert!(text.contains("OPEN") && text.contains("\u{00b7}edited"), "the edited sound reads as the factory one:\n{text}");

        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("flt") && small.contains("sound"), "60×16:\n{small}");
    }

    /// **The keys turn it, a sound recalls, a greyed row says why, the key
    /// row opens the list, and `u` takes it all back.**
    #[test]
    fn the_keys_turn_it_and_undo_takes_it_back() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Filter);
        open_panel(&mut rig, slot);
        let params = |rig: &Rig| rig.app.nav.tracks[track].fx_chain[slot].params.clone();

        // The sound row recalls as it lands.
        press(&mut rig.app, KeyCode::Char('l'));
        let mut want = default_natural_params().to_vec();
        recall(1, &mut want);
        assert_eq!(params(&rig), want, "slow sweep was not recalled whole");
        assert!(rig.app.live_status().unwrap_or_default().contains(SOUNDS[1].name));

        // The cutoff: a semitone a press, an octave a stride.
        press(&mut rig.app, KeyCode::Char('j'));
        assert_eq!(rig.app.nav.clip_view.fx.band, PARAM_CUTOFF);
        press(&mut rig.app, KeyCode::Char('L'));
        assert_eq!(params(&rig)[PARAM_CUTOFF], 1_800.0);
        press(&mut rig.app, KeyCode::Char('h'));
        assert_eq!(params(&rig)[PARAM_CUTOFF], 1_699.0);

        // The rate refuses while synced, and says why.
        rig.app.set_fx_param(track, slot, PARAM_SYNC, 1.0);
        rig.app.nav.clip_view.fx.band = PARAM_RATE;
        let before = params(&rig)[PARAM_RATE];
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_RATE], before);
        assert!(rig.app.live_status().unwrap_or_default().contains("sync off"), "no reason given");

        // j walks every row once, the key last among the envelope's.
        rig.app.nav.clip_view.fx.band = PARAM_SOUND;
        let mut seen = vec![PARAM_SOUND];
        for _ in 1..crate::ui::fx::FILTER_ROWS {
            press(&mut rig.app, KeyCode::Char('j'));
            seen.push(rig.app.nav.clip_view.fx.band);
        }
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..crate::ui::fx::FILTER_ROWS).collect::<Vec<_>>(), "a row walked twice or never");
        rig.app.nav.clip_view.fx.band = FILTER_ROW_KEY;
        press(&mut rig.app, KeyCode::Enter);
        assert!(rig.app.nav.side_picker.is_some(), "Enter on key did not open the list");
        press(&mut rig.app, KeyCode::Esc);

        // The type steps along its list.
        rig.app.nav.clip_view.fx.band = PARAM_TYPE;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(params(&rig)[PARAM_TYPE], 2.0, "lp 24 → ladder");

        let _ = rig.app.drain_mixer_commands();
        // The recall, the stride, the press back, sync and the type.
        for _ in 0..5 {
            rig.app.perform_undo();
        }
        assert_eq!(params(&rig), default_natural_params().to_vec(), "undo did not bring the open filter back");
        assert!(!rig.app.drain_mixer_commands().is_empty(), "undo never told the audio thread");
    }
}
