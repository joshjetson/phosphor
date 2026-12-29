//! The vocoder, end to end: the menu's question and the voice track it
//! sets up, one undo for both, the voice playing the synth live through
//! the mixer with the transport stopped, a vocoder with no voice or
//! bypassed passing the synth untouched, its panel and keys, and a session
//! round trip.
//!
//! The engine is held to the plan's measurements in
//! `phosphor_dsp::fx::vocoder`; what is under test here is everything
//! between, on the tape's rig — a synth that is a steady 1 kHz tone, so
//! the carrier needs no notes.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::state::{ConfirmKind, FxType};
    use phosphor_core::project::TrackKind;
    use phosphor_dsp::fx::vocoder::{PARAM_BANDS, PARAM_CARRIER, PARAM_HOLD, PARAM_SOUND, SOUNDS};

    use crate::test_fx_tape::tests::{assert_bit_identical, bin, press, screen, Rig};
    use crate::ui::fx::{VOC_ROWS, VOC_ROW_KEY};

    const FS: f64 = 44_100.0;
    const BLOCK: usize = 64;

    /// Choose the vocoder from the fx menu on the track under the cursor,
    /// as Enter on its row does. Answers its slot.
    fn menu_vocoder(rig: &mut Rig) -> usize {
        rig.app.nav.fx_menu.open = true;
        rig.app.nav.fx_menu.cursor = FxType::ALL.iter().position(|f| *f == FxType::Vocoder).expect("in the menu");
        rig.app.fx_menu_choose();
        let track = rig.app.nav.track_cursor;
        rig.app.nav.tracks[track].fx_chain.iter().position(|f| f.fx_type == FxType::Vocoder).expect("the vocoder went in")
    }

    /// The slot's panel open on the current track, focused.
    fn open_panel(rig: &mut Rig, slot: usize) {
        rig.app.open_fx_panel(slot);
        rig.app.nav.focused_pane = crate::state::Pane::ClipView;
    }

    fn voice_index(rig: &Rig) -> Option<usize> {
        rig.app.nav.tracks.iter().position(|t| t.kind == TrackKind::Audio && t.name.starts_with("voice"))
    }

    /// A voice-like buzz on input 1 at stream frame `n`: a 140 Hz pulse
    /// with harmonics to 3 kHz, in syllables three times a second.
    fn voice_at(n: usize) -> f32 {
        let t = n as f64 / FS;
        let syllable = 0.5 - 0.5 * (std::f64::consts::TAU * 3.0 * t).cos();
        let buzz: f64 = (1..=20).map(|k| (std::f64::consts::TAU * 140.0 * f64::from(k) * t).sin() / f64::from(k)).sum();
        (0.25 * syllable * buzz) as f32
    }

    /// `blocks` blocks through the live mixer, singing into input 1 when
    /// `sing`, from stream frame `from`.
    fn sing(rig: &mut Rig, blocks: usize, sing: bool, from: usize) -> Vec<f32> {
        let mut all = Vec::with_capacity(blocks * BLOCK * 2);
        let mut out = vec![0.0f32; BLOCK * 2];
        for b in 0..blocks {
            let input = rig.mixer.input_block(BLOCK);
            for (i, pair) in input.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let v = if sing { voice_at(from + b * BLOCK + i) } else { 0.0 };
                *pair = [v, v];
            }
            rig.mixer.process(&mut out, &[], &rig.transport);
            all.extend_from_slice(&out);
        }
        all
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// **Yes sets the voice up**: an audio track straight under the synth,
    /// on input 1, armed, monitoring and muted, keyed to the vocoder, the
    /// vocoder's panel still open on the synth, and words that say what to
    /// do next.
    #[test]
    fn yes_adds_a_voice_track_keyed_to_the_vocoder() {
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        let tracks = rig.app.nav.tracks.len();
        let slot = menu_vocoder(&mut rig);
        let modal = &rig.app.nav.confirm_modal;
        assert!(modal.open && modal.kind == ConfirmKind::VoiceTrack, "the vocoder did not ask for a voice");
        assert!(modal.message.contains("voice track on input 1"), "{}", modal.message);
        press(&mut rig.app, KeyCode::Char('y'));

        assert_eq!(rig.app.nav.tracks.len(), tracks + 1);
        let voice = voice_index(&rig).expect("a voice track");
        assert_eq!(voice, synth + 1, "the voice is not under the synth");
        let v = &rig.app.nav.tracks[voice];
        assert!(v.armed && v.monitor && v.muted, "armed {} monitor {} muted {}", v.armed, v.monitor, v.muted);
        assert_eq!(v.input, phosphor_core::audio_input::InputChoice::One);
        let key = &rig.app.nav.tracks[synth].fx_chain[slot].key;
        assert_eq!(key.source, v.mixer_id, "the vocoder is not keyed to the voice");
        assert_eq!(rig.app.nav.track_cursor, synth, "the cursor left the synth");
        assert_eq!(rig.app.nav.clip_view.fx.slot, Some(slot), "the vocoder's panel closed");
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("no input") || status.contains("headphones"), "{status}");
        assert!(status.chars().count() <= 60, "{status}");
    }

    /// **One `u` takes back the vocoder and its voice together**; one redo
    /// brings both back, the key found again on the voice.
    #[test]
    fn one_undo_takes_back_the_vocoder_and_its_voice() {
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        let tracks = rig.app.nav.tracks.len();
        menu_vocoder(&mut rig);
        press(&mut rig.app, KeyCode::Char('y'));
        rig.app.perform_undo();
        assert_eq!(rig.app.nav.tracks.len(), tracks, "the voice track stayed");
        assert!(rig.app.nav.tracks[synth].fx_chain.is_empty(), "the vocoder stayed");
        rig.app.perform_redo();
        let voice = voice_index(&rig).expect("the voice came back");
        let slot = rig.app.nav.tracks[synth].fx_chain.iter().position(|f| f.fx_type == FxType::Vocoder).expect("the vocoder came back");
        assert_eq!(rig.app.nav.tracks[synth].fx_chain[slot].key.source, rig.app.nav.tracks[voice].mixer_id, "redo left the key dangling");
        assert!(rig.app.nav.tracks[voice].muted);
    }

    /// **An armed audio track already there is offered first**, and used
    /// as it is: keyed, not muted, no new track.
    #[test]
    fn an_armed_audio_track_is_offered_first() {
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        rig.app.create_audio_track();
        let mic = rig.app.nav.track_cursor;
        rig.app.nav.tracks[mic].name = "Vocal 1".into();
        rig.app.nav.track_cursor = synth;
        let tracks = rig.app.nav.tracks.len();
        let slot = menu_vocoder(&mut rig);
        assert!(rig.app.nav.confirm_modal.message.contains("use 'Vocal 1' as the voice"), "{}", rig.app.nav.confirm_modal.message);
        press(&mut rig.app, KeyCode::Char('y'));
        assert_eq!(rig.app.nav.tracks.len(), tracks);
        assert_eq!(rig.app.nav.tracks[synth].fx_chain[slot].key.source, rig.app.nav.tracks[mic].mixer_id);
        assert!(!rig.app.nav.tracks[mic].muted, "the player's own track was muted");
        rig.app.perform_undo();
        assert!(rig.app.nav.tracks[synth].fx_chain.is_empty(), "one undo did not take the vocoder back");
    }

    /// **A computer's own mic and speakers keep the house's guard**: the
    /// voice track starts with monitoring off and the words say why and
    /// what to do — and an armed track that is not monitoring is not
    /// offered as the voice, since it would key the vocoder with silence.
    #[test]
    fn a_laptop_mic_keeps_monitoring_off_and_says_so() {
        let mut rig = Rig::with_tone();
        let (_, _, status) = phosphor_core::audio_input::input_ring(44_100);
        rig.app.nav.audio_setup.input =
            Some(phosphor_app::audio_track::setup::OpenInput { name: "MacBook Pro Microphone".into(), channels: 1, status });
        rig.app.nav.audio_setup.output = Some("MacBook Pro Speakers".into());
        let synth = rig.app.nav.track_cursor;
        rig.app.create_audio_track();
        let quiet = rig.app.nav.track_cursor;
        rig.app.nav.tracks[quiet].monitor = false;
        rig.app.nav.track_cursor = synth;
        menu_vocoder(&mut rig);
        assert!(rig.app.nav.confirm_modal.message.contains("add a voice track"), "a silent track was offered: {}", rig.app.nav.confirm_modal.message);
        press(&mut rig.app, KeyCode::Char('y'));
        let voice = voice_index(&rig).expect("a voice track");
        assert!(!rig.app.nav.tracks[voice].monitor, "monitoring was forced on beside the speakers");
        let status = rig.app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("monitoring off") && status.contains("headphones"), "{status}");
    }

    /// **A group, a return and the master refuse a vocoder**, which could
    /// never take a voice there: from the menu, as a pasted effect and in a
    /// pasted chain — the chain left as it was, the reason said in plain
    /// words that fit the narrowest bar.
    #[test]
    fn a_strip_with_no_key_refuses_a_vocoder() {
        use phosphor_app::fx::vocoder::REFUSED;
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        assert!(REFUSED.chars().count() <= 60);
        let strip = crate::state::TrackState::new("group 1", 0, false, TrackKind::Group, vec![]);
        rig.app.build_group(strip, (synth, synth));
        let group = rig.app.nav.tracks.iter().position(|t| t.kind == TrackKind::Group).expect("a group");
        let ret = rig.app.nav.return_row(phosphor_core::fx::ReturnSlot::at(0)).expect("a return");
        let master = rig.app.nav.tracks.iter().position(|t| t.is_master()).expect("the master");
        // Something to paste: a vocoder copied from the synth, and its chain.
        let synth = rig.app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).unwrap();
        let slot = rig.add_fx(synth, FxType::Vocoder);
        rig.app.nav.track_cursor = synth;
        rig.app.copy_fx(slot);
        rig.app.copy_chain();
        for strip in [group, ret, master] {
            rig.app.nav.track_cursor = strip;
            let before = rig.app.nav.tracks[strip].fx_chain.clone();
            let outcome = rig.app.nav.add_fx(FxType::Vocoder);
            assert!(matches!(outcome, phosphor_app::state::FxAdd::Refused(REFUSED)), "strip {strip} took a vocoder from the menu");
            rig.app.apply_fx_add(outcome);
            assert_eq!(rig.app.live_status(), Some(REFUSED));
            rig.app.paste_fx(None);
            rig.app.paste_chain();
            assert!(!rig.app.nav.confirm_modal.open, "strip {strip} asked to replace its chain with one it refuses");
            assert_eq!(rig.app.live_status(), Some(REFUSED));
            assert_eq!(rig.app.nav.tracks[strip].fx_chain, before, "strip {strip} changed");
        }
        // A synth and a mic's track take one.
        rig.app.create_audio_track();
        let outcome = rig.app.nav.add_fx(FxType::Vocoder);
        assert!(matches!(outcome, phosphor_app::state::FxAdd::Added { .. }), "a mic's track refused");
        rig.app.apply_fx_add(outcome);
    }

    /// **No keeps the vocoder, waiting**: no track, no key, and one undo
    /// takes the vocoder back.
    #[test]
    fn no_leaves_the_vocoder_waiting_for_a_voice() {
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        let tracks = rig.app.nav.tracks.len();
        let slot = menu_vocoder(&mut rig);
        press(&mut rig.app, KeyCode::Char('n'));
        assert_eq!(rig.app.nav.tracks.len(), tracks);
        assert!(rig.app.nav.tracks[synth].fx_chain[slot].key.source.is_none());
        assert!(rig.app.live_status().unwrap_or_default().contains("enter on voice"));
        rig.app.perform_undo();
        assert!(rig.app.nav.tracks[synth].fx_chain.is_empty());
    }

    /// **The voice plays the synth live, the transport stopped**: singing
    /// into input 1 shapes the tone; silence is silence; the muted voice
    /// itself is not heard.
    #[test]
    fn the_voice_plays_the_synth_live() {
        let mut rig = Rig::with_tone();
        menu_vocoder(&mut rig);
        press(&mut rig.app, KeyCode::Char('y'));
        rig.settle_commands();
        assert!(!rig.transport.is_playing());
        let quiet = sing(&mut rig, 400, false, 0);
        assert!(peak(&quiet[quiet.len() / 2..]) < 1e-4, "the vocoder sounded with nobody singing: {}", peak(&quiet));
        let sung = sing(&mut rig, 800, true, 0);
        let sung = &sung[sung.len() / 2..];
        let tone = bin(sung, 1_000.0);
        assert!(tone > 0.01, "singing did not play the synth: {tone}");
        assert!(bin(sung, 140.0) < tone / 30.0, "the muted voice was heard: {} against {tone}", bin(sung, 140.0));
    }

    /// **No voice, or bypassed, it passes the synth untouched**, to the
    /// bit.
    #[test]
    fn no_voice_or_bypassed_passes_the_synth_untouched() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();

        let mut lone = Rig::with_tone();
        let track = lone.app.nav.track_cursor;
        lone.add_fx(track, FxType::Vocoder);
        assert_bit_identical(&lone.full_render(), &bare, "a vocoder with no voice");

        let mut bypassed = Rig::with_tone();
        menu_vocoder(&mut bypassed);
        press(&mut bypassed.app, KeyCode::Char('y'));
        let slot = 0;
        bypassed.app.toggle_fx_bypass(slot);
        assert!(bypassed.app.nav.tracks[bypassed.app.nav.track_cursor].fx_chain[slot].bypass);
        assert_bit_identical(&bypassed.full_render(), &bare, "a bypassed vocoder");
    }

    /// **The voice gone, it passes the synth on dry** and its row says
    /// which track went.
    #[test]
    fn the_voice_deleted_leaves_the_synth_dry() {
        let mut dry = Rig::with_tone();
        let bare = dry.full_render();
        let mut rig = Rig::with_tone();
        let synth = rig.app.nav.track_cursor;
        let slot = menu_vocoder(&mut rig);
        press(&mut rig.app, KeyCode::Char('y'));
        let voice = voice_index(&rig).unwrap();
        rig.app.remove_track(voice);
        rig.app.nav.track_cursor = synth;
        assert_bit_identical(&rig.full_render(), &bare, "a vocoder whose voice was deleted");
        open_panel(&mut rig, slot);
        let at = phosphor_app::sidechain::KeyAt { track: synth, slot };
        assert_eq!(phosphor_app::sidechain::label(&rig.app.nav, at), "voice (missing)");
    }

    /// **The keys**: j walks the panel's reading order with the voice row
    /// among the voice's controls; Enter there opens the list of tracks;
    /// `f` holds; the band count steps along its counts; a sound with a
    /// carrier of its own brings it.
    #[test]
    fn the_keys_walk_turn_and_hold() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Vocoder);
        open_panel(&mut rig, slot);
        let mut seen = vec![rig.app.nav.clip_view.fx.band];
        for _ in 1..VOC_ROWS {
            press(&mut rig.app, KeyCode::Char('j'));
            seen.push(rig.app.nav.clip_view.fx.band);
        }
        let key_at = seen.iter().position(|&r| r == VOC_ROW_KEY).expect("the key row is walked");
        assert_eq!(seen[key_at - 1], phosphor_dsp::fx::vocoder::PARAM_VOICE);
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..VOC_ROWS).collect::<Vec<_>>(), "a row walked twice or never");

        rig.app.nav.clip_view.fx.band = VOC_ROW_KEY;
        press(&mut rig.app, KeyCode::Enter);
        assert!(rig.app.nav.side_picker.is_some(), "Enter on voice did not open the list");
        press(&mut rig.app, KeyCode::Esc);

        press(&mut rig.app, KeyCode::Char('f'));
        assert_eq!(rig.app.nav.tracks[track].fx_chain[slot].params[PARAM_HOLD], 1.0);
        press(&mut rig.app, KeyCode::Char('f'));
        assert_eq!(rig.app.nav.tracks[track].fx_chain[slot].params[PARAM_HOLD], 0.0);

        rig.app.nav.clip_view.fx.band = PARAM_BANDS;
        press(&mut rig.app, KeyCode::Char('l'));
        assert_eq!(rig.app.nav.tracks[track].fx_chain[slot].params[PARAM_BANDS], 24.0);
        press(&mut rig.app, KeyCode::Char('h'));
        press(&mut rig.app, KeyCode::Char('h'));
        assert_eq!(rig.app.nav.tracks[track].fx_chain[slot].params[PARAM_BANDS], 16.0);

        let robot = SOUNDS.iter().position(|s| s.name == "robot").expect("a robot sound");
        rig.app.nav.clip_view.fx.band = PARAM_SOUND;
        for _ in 0..robot {
            press(&mut rig.app, KeyCode::Char('l'));
        }
        let params = &rig.app.nav.tracks[track].fx_chain[slot].params;
        assert_eq!(params[PARAM_SOUND], robot as f32);
        assert!(phosphor_dsp::fx::vocoder::matches_sound(params), "the robot did not recall whole");
        assert_eq!(phosphor_dsp::fx::vocoder::carrier_of(params), phosphor_dsp::fx::vocoder::Carrier::Robot);
        assert!(rig.app.live_status().unwrap_or_default().contains("robot"));
    }

    /// **The panel names itself and what it is missing at every size**, and
    /// never panics, down to a single cell.
    #[test]
    fn the_panel_draws_at_every_size() {
        let mut rig = Rig::with_tone();
        let track = rig.app.nav.track_cursor;
        let slot = rig.add_fx(track, FxType::Vocoder);
        open_panel(&mut rig, slot);
        let wide = screen(&rig.app, 200, 50);
        for expected in ["VOCODER", "\u{25C2} PLAIN \u{25B8}", "VOICE", "BANDS", "TONE", "OUTPUT", "no voice", "voice: none"] {
            assert!(wide.contains(expected), "200x50 lacks {expected:?}:\n{wide}");
        }
        let middle = screen(&rig.app, 140, 40);
        assert!(middle.contains("no voice") && (middle.contains("VOCODER") || middle.contains(" voc ")), "140x40:\n{middle}");
        let small = screen(&rig.app, 60, 16);
        assert!(small.contains("voc") || small.contains("VOCODER"), "60x16:\n{small}");
        for (w, h) in [(1, 1), (2, 3), (20, 5), (59, 15), (80, 24), (100, 30), (121, 33), (160, 60)] {
            let _ = screen(&rig.app, w, h);
        }
    }

    /// **A session brings it back** — every control, and the key on the
    /// voice track, by the voice's new id.
    #[test]
    fn a_session_keeps_the_vocoder_and_its_voice() {
        let dir = phosphor_app::paths::ScratchDir::new("phosphor-vocoder-session");
        let path = dir.join("vocoder.phos").to_string_lossy().to_string();
        let mut saving = Rig::with_tone();
        let synth = saving.app.nav.track_cursor;
        let slot = menu_vocoder(&mut saving);
        press(&mut saving.app, KeyCode::Char('y'));
        saving.app.set_fx_param(synth, slot, PARAM_CARRIER, 0.0);
        saving.app.set_fx_param(synth, slot, PARAM_BANDS, 16.0);
        let params = saving.app.nav.tracks[synth].fx_chain[slot].params.clone();
        assert!(saving.app.do_save(&path));

        let mut rig = Rig::new();
        rig.app.do_load(&path);
        let synth = rig.app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).expect("the synth");
        let voice = voice_index(&rig).expect("the voice track");
        let fx = &rig.app.nav.tracks[synth].fx_chain[slot];
        assert_eq!(fx.fx_type, FxType::Vocoder);
        assert_eq!(fx.params, params);
        assert_eq!(fx.key.source, rig.app.nav.tracks[voice].mixer_id, "the key did not find the voice");
        let v = &rig.app.nav.tracks[voice];
        assert!(v.muted && v.armed && v.monitor);
    }
}
