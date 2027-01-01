//! The chordulator driven the way the front end drives it: where it may
//! go, where it lands in the rack, its panel, copy and paste, the follow it
//! stands in front of, printing, saving and undo.

#[cfg(test)]
mod tests {
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::midi_fx::{Follow, Heard, MAX_MIDI_FX_SLOTS};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{ConfirmKind, InstrumentType, MidiFxType};
    use crate::test_support::screen;

    fn fresh() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn app_with(instrument: InstrumentType) -> (App, usize) {
        let mut app = fresh();
        app.create_instrument_track(instrument);
        let ti = app.nav.track_cursor;
        (app, ti)
    }

    fn types(app: &App, ti: usize) -> Vec<MidiFxType> {
        app.nav.tracks[ti].midi_fx.iter().map(|s| s.fx_type).collect()
    }

    fn status(app: &App) -> String {
        app.status_message.clone().map(|(m, _)| m).unwrap_or_default()
    }

    /// Added in any order, the devices sit chord → chordulator → tonnetz →
    /// arp, and the rack holds exactly one of each.
    #[test]
    fn the_rack_holds_one_of_each_in_signal_order() {
        assert_eq!(MAX_MIDI_FX_SLOTS, 4);
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Arp);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        app.add_midi_fx(ti, MidiFxType::Tonnetz);
        app.add_midi_fx(ti, MidiFxType::Chord);
        assert_eq!(types(&app, ti), vec![MidiFxType::Chord, MidiFxType::Chordulator, MidiFxType::Tonnetz, MidiFxType::Arp]);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        assert_eq!(app.nav.tracks[ti].midi_fx.len(), 4, "a second chordulator slipped in");
        assert_eq!(status(&app), "this track already has a chordulator");
    }

    /// Harmony devices refuse notes that are not pitches, in words; the arp
    /// still rolls a drum kit; nothing goes on an audio track.
    #[test]
    fn pitched_devices_refuse_drums_pads_and_audio() {
        let (mut app, ti) = app_with(InstrumentType::DrumRack);
        for device in [MidiFxType::Chordulator, MidiFxType::Chord] {
            app.add_midi_fx(ti, device);
            assert!(app.nav.tracks[ti].midi_fx.is_empty(), "{device:?} went on a Drum Rack");
            let said = status(&app);
            assert!(said.contains("needs pitched notes") && said.chars().count() <= 60, "{said}");
        }
        app.add_midi_fx(ti, MidiFxType::Arp);
        assert_eq!(types(&app, ti), vec![MidiFxType::Arp], "the arp rolls drums");

        let (mut app, ti) = app_with(InstrumentType::Sampler);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        assert!(app.nav.tracks[ti].midi_fx.is_empty(), "a chordulator went on sampler pads");
        assert!(status(&app).contains("keys mode"), "{}", status(&app));

        let mut app = fresh();
        app.create_audio_track();
        let ti = app.nav.track_cursor;
        app.add_midi_fx(ti, MidiFxType::Arp);
        assert!(app.nav.tracks[ti].midi_fx.is_empty());
        assert_eq!(status(&app), "midi effects need an instrument track");
    }

    /// One undo lifts the device, one redo puts it back; a knob turn is its
    /// own step.
    #[test]
    fn adding_and_turning_undo_and_redo() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        app.set_midi_fx_param(ti, 0, 1, 1.0);
        assert_eq!(MidiFxType::Chordulator.value_text(1, 1.0), "chords");
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params[1], 0.0, "the turn did not undo");
        app.perform_undo();
        assert!(app.nav.tracks[ti].midi_fx.is_empty(), "the add did not undo");
        app.perform_redo();
        assert_eq!(types(&app, ti), vec![MidiFxType::Chordulator]);
    }

    /// The panel's knobs speak words: the split a note, the rest by name.
    #[test]
    fn the_knobs_read_in_words() {
        let t = MidiFxType::Chordulator;
        assert_eq!(t.value_text(0, 60.0), "C4");
        assert_eq!(t.value_text(1, 0.0), "scale");
        assert_eq!(t.value_text(2, 1.0), "silent");
        assert_eq!(t.value_text(3, 1.0), "on");
        assert_eq!(t.menu_label(), "chordulator \u{00b7} midi");
    }

    /// The device crosses a session file by name with its knobs; a file
    /// without it opens as it always did.
    #[test]
    fn the_device_saves_and_opens() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        app.set_midi_fx_param(ti, 0, 0, 55.0);
        app.set_midi_fx_param(ti, 0, 3, 0.0);
        let stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        assert_eq!(stored[0].kind, "chordulator");
        let (rack, dropped) = crate::session::midi_fx_from_session(&stored);
        assert_eq!(dropped, 0);
        assert_eq!(rack, app.nav.tracks[ti].midi_fx);
    }

    /// `y` copies the device with its settings; `p` on another track puts
    /// it in its place there as one undo step, and asks before replacing.
    #[test]
    fn copy_and_paste_carry_the_settings() {
        let (mut app, first) = app_with(InstrumentType::Synth);
        app.add_midi_fx(first, MidiFxType::Chordulator);
        app.set_midi_fx_param(first, 0, 0, 52.0);
        app.copy_midi_fx(0);
        app.create_instrument_track(InstrumentType::Synth);
        let second = app.nav.track_cursor;
        app.add_midi_fx(second, MidiFxType::Arp);
        app.paste_midi_fx();
        assert_eq!(types(&app, second), vec![MidiFxType::Chordulator, MidiFxType::Arp]);
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[0], 52.0, "the settings did not travel");
        app.perform_undo();
        assert_eq!(types(&app, second), vec![MidiFxType::Arp], "one u lifts the paste");

        // A track that has one is asked first, and keeps it on a no.
        app.add_midi_fx(second, MidiFxType::Chordulator);
        app.paste_midi_fx();
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::ReplaceMidiFx);
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[0], 60.0, "replaced before the answer");
        app.execute_confirm(ConfirmKind::ReplaceMidiFx);
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[0], 52.0);
        app.perform_undo();
        assert_eq!(app.nav.tracks[second].midi_fx[0].params[0], 60.0, "one u brings the old settings back");

        // Drums refuse a pasted chordulator the way they refuse an added one.
        app.create_instrument_track(InstrumentType::DrumRack);
        let drums = app.nav.track_cursor;
        app.paste_midi_fx();
        assert!(app.nav.tracks[drums].midi_fx.is_empty());
    }

    /// A live chordulator fits the notes itself, so the track's chord
    /// follow stands aside — in the engine and when the player asks.
    #[test]
    fn follow_stands_aside_for_a_live_chordulator() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.write_follow(ti, Follow::Scale);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        let track = &app.nav.tracks[ti];
        assert_eq!(track.engine_follow(), Follow::Off);
        let handle = track.handle.clone().unwrap();
        let engine = || Follow::from_u8(handle.config.follow.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(engine(), Follow::Off, "the engine still follows");
        // The mode it stands in front of stays in sight on the strip.
        assert!(screen(&app, 120, 32).contains(" scl"), "the overridden follow vanished");
        // And the rack's hint bar offers the copy on a MIDI row.
        app.nav.clip_view.focus = crate::state::ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = crate::state::FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        app.nav.focus_pane(crate::state::Pane::ClipView);
        app.status_message = None;
        assert!(screen(&app, 120, 32).contains("y/p\u{00b7}copy"), "no copy on the hint bar");
        app.cycle_follow();
        assert!(status(&app).contains("chordulator leads"), "{}", status(&app));
        app.set_midi_fx_bypass(ti, 0, true);
        assert_eq!(engine(), Follow::Scale, "a bypassed chordulator leads nothing");
    }

    /// The panel names the chord the engine hears the left hand holding,
    /// and says plainly when there is none — at the smallest size too.
    #[test]
    fn the_panel_names_the_left_hand() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        app.nav.clip_view.fx.open_midi(0);
        app.nav.clip_view.clip_tab = crate::state::ClipTab::Fx;
        app.nav.clip_view_visible = true;
        let shown = screen(&app, 120, 32);
        assert!(shown.contains("chords below C4 \u{00b7} melody fits above"), "{shown}");
        assert!(shown.contains("no chord yet"), "{shown}");
        let handle = app.nav.tracks[ti].handle.clone().unwrap();
        let c7_over_e = Heard::recognise(1 | 1 << 4 | 1 << 7 | 1 << 10, 4);
        handle.left_hand.store(c7_over_e.to_bits(true), std::sync::atomic::Ordering::Relaxed);
        // The voicing that named it, E2 C3 G3 Bb3 — spelled from C
        // mixolydian, F major's notes, so a flat — and a right hand
        // pressing B4 fitted up to C5.
        handle.hand_keys.store(phosphor_core::midi_fx::HandKeys {
            chord: 1 << 40 | 1 << 48 | 1 << 55 | 1 << 58,
            pressed: 1 << 71,
            fitted: 1 << 72,
            again: 0,
        }, 0);
        let shown = screen(&app, 120, 32);
        assert!(shown.contains("C7/E  held"), "{shown}");
        assert!(shown.contains("E2 \u{00b7} C3 \u{00b7} G3 \u{00b7} Bb3"), "{shown}");
        assert!(shown.contains("you played B4"), "{shown}");
        assert!(shown.contains("it sounds  C5"), "{shown}");
        // The smallest terminal still names the chord, and odd sizes draw
        // without a panic.
        assert!(screen(&app, 60, 16).contains("C7/E"), "{}", screen(&app, 60, 16));
        for (w, h) in [(61, 17), (83, 20), (84, 12), (99, 23), (200, 60)] {
            let _ = screen(&app, w, h);
        }
    }

    /// `c` prints both hands as they sound: the left as played, the right
    /// fitted to it — and one undo brings back what was played.
    #[test]
    fn print_bakes_the_fitted_notes() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        let bar = phosphor_core::transport::Transport::PPQ * 4;
        let mut clip = crate::state::Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: bar,
            notes: Vec::new(),
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        };
        // C major in the left hand, F# and C# struck with it on the right.
        clip.notes = [48u8, 52, 55, 66, 73].iter().map(|&n| NoteSnapshot::new(n, 100, 0, bar / 2)).collect();
        app.nav.tracks[ti].clips.push(clip);
        app.nav.open_clip_view(ti, 0);
        app.add_midi_fx(ti, MidiFxType::Chordulator);
        app.set_midi_fx_param(ti, 0, 1, 1.0);
        app.commit_midi_fx();
        let mut printed: Vec<u8> = app.nav.tracks[ti].clips[0].notes.iter().map(|n| n.note).collect();
        printed.sort_unstable();
        // Fitted to C E G: F# goes up to G, C# down to C.
        assert_eq!(printed, vec![48, 52, 55, 67, 72], "printed {printed:?}");
        app.perform_undo();
        let mut played: Vec<u8> = app.nav.tracks[ti].clips[0].notes.iter().map(|n| n.note).collect();
        played.sort_unstable();
        assert_eq!(played, vec![48, 52, 55, 66, 73]);
    }
}
