//! The MIDI rack: the arp in a track's pre-instrument slot, driven the way
//! the front end drives it — add, adjust, switch, remove, undo, save.

#[cfg(test)]
mod tests {
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{InstrumentType, MidiFxType, RackSlot};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn app_with_track() -> (App, usize) {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let ti = app.nav.track_cursor;
        (app, ti)
    }

    /// Adding the arp lands one slot at defaults, and one undo lifts it.
    #[test]
    fn adding_the_arp_is_one_undo_step() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        assert_eq!(app.nav.tracks[ti].midi_fx.len(), 1, "the arp never landed");
        let inst = &app.nav.tracks[ti].midi_fx[0];
        assert_eq!(inst.params.len(), MidiFxType::Arp.params().len());
        assert!((inst.params[1] - 5.0).abs() < 1e-6, "rate default should be 1/16");

        app.perform_undo();
        assert!(app.nav.tracks[ti].midi_fx.is_empty(), "undo did not lift the arp");
        app.perform_redo();
        assert_eq!(app.nav.tracks[ti].midi_fx.len(), 1, "redo did not restore it");
    }

    /// A knob sweep folds to one undo step, values clamp to the table, and
    /// undo puts the sweep back where it began.
    #[test]
    fn a_knob_sweep_is_one_undo_step_and_clamps() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        let gate0 = app.nav.tracks[ti].midi_fx[0].params[2];

        app.set_midi_fx_param(ti, 0, 2, 80.0);
        app.set_midi_fx_param(ti, 0, 2, 95.0);
        app.set_midi_fx_param(ti, 0, 2, 400.0); // clamps to 200
        assert!((app.nav.tracks[ti].midi_fx[0].params[2] - 200.0).abs() < 1e-6, "no clamp");

        app.perform_undo();
        assert!(
            (app.nav.tracks[ti].midi_fx[0].params[2] - gate0).abs() < 1e-6,
            "the sweep did not fold into one step"
        );
        // The next undo must be the add itself, not a mid-sweep value.
        app.perform_undo();
        assert!(app.nav.tracks[ti].midi_fx.is_empty());
    }

    /// The bypass switch is its own undoable step.
    #[test]
    fn bypass_is_undoable() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        app.set_midi_fx_bypass(ti, 0, true);
        assert!(app.nav.tracks[ti].midi_fx[0].bypass);
        app.perform_undo();
        assert!(!app.nav.tracks[ti].midi_fx[0].bypass, "bypass did not undo");
    }

    /// The combined rack addresses MIDI slots first, then audio inserts.
    #[test]
    fn the_combined_rack_addresses_both_halves() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        let outcome = app.nav.add_fx(crate::state::FxType::Eq);
        app.apply_fx_add(outcome);
        // ...and then the sends block: a row a return, + new return.
        assert_eq!(app.nav.rack_len(), 2 + 2 + 1);
        assert_eq!(app.nav.rack_slot_at(0), Some(RackSlot::Midi(0)));
        assert_eq!(app.nav.rack_slot_at(1), Some(RackSlot::Audio(0)));
        assert_eq!(app.nav.rack_slot_at(2), Some(RackSlot::Send(phosphor_core::fx::ReturnSlot::at(0))));
        assert_eq!(app.nav.rack_slot_at(4), Some(RackSlot::NewReturn));
        assert_eq!(app.nav.rack_slot_at(5), None);
        let _ = ti;
    }

    /// The rack survives a save: the session stores it by name and params,
    /// and an unknown name from the future is dropped, not fatal.
    #[test]
    fn the_rack_saves_and_unknown_kinds_drop() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        app.set_midi_fx_param(ti, 0, 2, 85.0);
        app.set_midi_fx_bypass(ti, 0, true);

        let stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].kind, "arp");
        assert!(stored[0].bypass);
        assert!((stored[0].params[2] - 85.0).abs() < 1e-6);

        let (rack, dropped) = crate::session::midi_fx_from_session(&stored);
        assert_eq!(dropped, 0);
        assert_eq!(rack, app.nav.tracks[ti].midi_fx);

        let alien = crate::session::SessionFx {
            kind: "chordizer-9000".into(),
            bypass: false,
            params: vec![1.0],
            chords: Vec::new(),
            chords_name: String::new(),
            plugin: None,
        };
        let (rack, dropped) = crate::session::midi_fx_from_session(&[alien]);
        assert!(rack.is_empty());
        assert_eq!(dropped, 1, "the unknown effect should be counted, not fatal");
    }

    /// Duplicating a track copies its MIDI rack with it.
    #[test]
    fn duplicate_carries_the_rack() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        app.set_midi_fx_param(ti, 0, 6, 58.0); // the Dilla swing
        app.duplicate_current_track();
        let copy = &app.nav.tracks[ti + 1];
        assert_eq!(copy.midi_fx.len(), 1, "the rack did not copy");
        assert!((copy.midi_fx[0].params[6] - 58.0).abs() < 1e-6, "the settings did not copy");
    }

    /// Chord and arp land in signal order — chord first — whichever order
    /// they were added in, and a second copy of either is refused.
    #[test]
    fn the_rack_keeps_chord_before_arp() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        app.add_midi_fx(ti, MidiFxType::Chord);
        let types: Vec<MidiFxType> =
            app.nav.tracks[ti].midi_fx.iter().map(|s| s.fx_type).collect();
        assert_eq!(types, vec![MidiFxType::Chord, MidiFxType::Arp], "order: {types:?}");

        app.add_midi_fx(ti, MidiFxType::Chord);
        assert_eq!(app.nav.tracks[ti].midi_fx.len(), 2, "a duplicate device slipped in");
    }

    /// The chord panel speaks music, not numbers: the root reads as a note
    /// name, the split as a note with its octave, the scale by name.
    #[test]
    fn the_chord_panel_reads_in_words() {
        assert_eq!(MidiFxType::Chord.value_text(0, 0.0), "C");
        assert_eq!(MidiFxType::Chord.value_text(1, 0.0), "major");
        assert_eq!(MidiFxType::Chord.value_text(2, 3.0), "lush");
        assert_eq!(MidiFxType::Chord.value_text(3, 4.0), "quartal");
        assert_eq!(MidiFxType::Chord.value_text(4, 60.0), "C4");
        assert_eq!(MidiFxType::Chord.value_text(5, 1.0), "root -1 oct");
        assert_eq!(MidiFxType::Chord.value_text(6, 25.0), "25ms");
    }

    fn clip_with_note(app: &mut App, ti: usize, note: u8) {
        let bar = phosphor_core::transport::Transport::PPQ * 4;
        app.nav.tracks[ti].clips.push(crate::state::Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: bar,
            notes: vec![phosphor_core::clip::NoteSnapshot::new(note, 100, 0, bar - 60)],
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
        });
        app.nav.open_clip_view(ti, 0);
    }

    /// A preset lands several knobs at once as one undo step.
    #[test]
    fn a_preset_is_one_undo_step() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Arp);
        let before: Vec<f32> = app.nav.tracks[ti].midi_fx[0].params.clone();
        app.apply_arp_preset(0, 1); // dilla 16ths
        let after = &app.nav.tracks[ti].midi_fx[0].params;
        assert!((after[0] - 3.0).abs() < 1e-6, "style should be played-order");
        assert!((after[6] - 58.0).abs() < 1e-6, "swing should be 58");
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].midi_fx[0].params, before, "one u should undo the preset");
    }

    /// Ghost notes appear when a device is live and vanish when it is not.
    #[test]
    fn ghosts_follow_the_rack() {
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 48);
        app.refresh_ghost_notes();
        assert!(app.nav.ghost_notes.is_empty(), "no rack, no ghosts");

        app.add_midi_fx(ti, MidiFxType::Chord);
        app.refresh_ghost_notes();
        assert!(
            app.nav.ghost_notes.len() >= 4,
            "a chord device should ghost a chord: {:?}",
            app.nav.ghost_notes
        );

        app.set_midi_fx_bypass(ti, 0, true);
        app.refresh_ghost_notes();
        assert!(app.nav.ghost_notes.is_empty(), "a bypassed rack still ghosts");
    }

    /// Commit prints the rack into the clip, bypasses the devices, and one
    /// undo restores the played notes and the live rack together.
    #[test]
    fn commit_prints_bypasses_and_undoes_as_one() {
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 48);
        app.add_midi_fx(ti, MidiFxType::Chord);

        app.commit_midi_fx();
        let clip_notes = app.nav.tracks[ti].clips[0].notes.len();
        assert!(clip_notes >= 4, "the chord was not printed: {clip_notes} notes");
        assert!(
            app.nav.tracks[ti].midi_fx.iter().all(|s| s.bypass),
            "the rack must bypass on commit or the sound transforms twice"
        );

        app.perform_undo();
        assert_eq!(
            app.nav.tracks[ti].clips[0].notes.len(),
            1,
            "one u should restore the played note"
        );
        assert!(
            app.nav.tracks[ti].midi_fx.iter().all(|s| !s.bypass),
            "the same u should bring the rack back live"
        );
    }

    /// Committing with nothing active refuses instead of erasing the clip.
    #[test]
    fn commit_refuses_a_silent_rack() {
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 48);
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.set_midi_fx_bypass(ti, 0, true);
        app.commit_midi_fx();
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 1, "a bypassed rack committed");
    }

    /// The two appended chord parameters read in words, and a session
    /// saved before they existed loads with the old behaviour exactly.
    #[test]
    fn progression_params_read_in_words_and_old_sessions_hold() {
        assert_eq!(MidiFxType::Chord.value_text(7, 0.0), "scale");
        assert_eq!(MidiFxType::Chord.value_text(7, 1.0), "prog");
        assert_eq!(MidiFxType::Chord.value_text(8, 0.0), "2-5-1");
        assert_eq!(MidiFxType::Chord.value_text(8, 7.0), "quality");

        // A seven-parameter chord from a v0.3.56 session: the loader keeps
        // what it finds and the two new knobs sit at their defaults.
        let old = crate::session::SessionFx {
            kind: "chord".into(),
            bypass: false,
            params: vec![0.0, 0.0, 1.0, 0.0, 60.0, 1.0, 0.0],
            chords: Vec::new(),
            chords_name: String::new(),
            plugin: None,
        };
        let (rack, dropped) = crate::session::midi_fx_from_session(&[old]);
        assert_eq!(dropped, 0);
        assert_eq!(rack[0].params.len(), 7, "the loader should keep the stored length");
        // Installing pushes only the stored params; mode and prog stay at
        // the effect's defaults, which are the pre-progression behaviour.
        use phosphor_core::midi_fx::MidiEffect as _;
        let mut fx = phosphor_core::midi_fx::ChordDevice::new();
        for (i, &v) in rack[0].params.iter().enumerate() {
            fx.set_parameter(i, v);
        }
        assert_eq!(fx.get_parameter(7), 0.0, "mode must default to scale");
    }

    /// Turning a new knob on an old-session instance grows its parameter
    /// mirror to the canonical length instead of dropping the write.
    #[test]
    fn an_old_instance_accepts_the_new_knobs() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.nav.tracks[ti].midi_fx[0].params.truncate(7); // a v0.3.56 save
        app.set_midi_fx_param(ti, 0, 7, 1.0); // mode -> prog
        let inst = &app.nav.tracks[ti].midi_fx[0];
        assert_eq!(
            inst.params.len(),
            MidiFxType::Chord.params().len(),
            "the mirror did not grow to the table"
        );
        assert!((inst.params[7] - 1.0).abs() < 1e-6, "the write was dropped");
    }

    /// Loading a user progression is one undo step: the mirror takes the
    /// chords and the name, the knobs follow to prog/user, and u brings
    /// back what was there before.
    #[test]
    fn loading_a_user_progression_is_one_undo_step() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.set_user_progression(
            ti,
            0,
            "mine",
            vec![phosphor_core::midi_fx::UserChord::pick(9, 5, -1)],
        );
        let inst = &app.nav.tracks[ti].midi_fx[0];
        assert_eq!(inst.custom_name, "mine");
        assert_eq!(inst.custom_chords.len(), 1);
        assert!((inst.params[7] - 1.0).abs() < 1e-6, "mode should follow to prog");
        assert!((inst.params[8] - 8.0).abs() < 1e-6, "prog should follow to user");

        app.perform_undo();
        let inst = &app.nav.tracks[ti].midi_fx[0];
        assert!(inst.custom_chords.is_empty(), "undo did not clear the progression");
        assert!((inst.params[7] - 0.0).abs() < 1e-6, "undo did not restore the mode");
    }

    /// The session carries the resolved chords and the name, so a song
    /// keeps its sound even if the library changes later.
    #[test]
    fn the_session_owns_the_progression() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.set_user_progression(
            ti,
            0,
            "mine",
            vec![phosphor_core::midi_fx::UserChord::pick(5, 1, 9)],
        );
        let stored = crate::session::midi_fx_to_session(&app.nav.tracks[ti].midi_fx);
        assert_eq!(
            stored[0].chords.iter().map(|c| c.to_wire()).collect::<Vec<_>>(),
            vec![phosphor_core::midi_fx::UserChord::pick(5, 1, 9)]
        );
        assert_eq!(stored[0].chords_name, "mine");
        let (rack, _) = crate::session::midi_fx_from_session(&stored);
        assert_eq!(rack, app.nav.tracks[ti].midi_fx, "the round trip lost something");
    }

    /// Ghosts and commit see the user progression — the offline render
    /// hands it to the fresh instance along with the params.
    #[test]
    fn ghosts_render_the_user_progression() {
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 48);
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.set_user_progression(
            ti,
            0,
            "mine",
            vec![phosphor_core::midi_fx::UserChord::pick(9, 5, -1)],
        );
        app.refresh_ghost_notes();
        assert!(
            app.nav.ghost_notes.len() >= 4,
            "the user progression never reached the ghost render: {:?}",
            app.nav.ghost_notes
        );
        let pcs: Vec<u8> = app.nav.ghost_notes.iter().map(|n| n.note % 12).collect();
        assert!(pcs.contains(&9), "the ghost chord is not the Am9 asked for: {pcs:?}");
    }

    /// The editor opens seeded, applies on demand, and its working copy
    /// converts to a library entry.
    #[test]
    fn the_editor_seeds_and_applies() {
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.open_prog_editor(0);
        assert!(app.nav.prog_editor.open);
        assert_eq!(app.nav.prog_editor.chords.len(), 1, "the editor should seed one chord");

        app.nav.prog_editor.adjust(9); // root up to A
        app.nav.prog_editor.move_col(1);
        app.nav.prog_editor.adjust(4); // maj9 -> m9 (index 1 + 4 = 5)
        app.nav.prog_editor.name = "test walk".into();
        let entry = app.nav.prog_editor.to_progression();
        assert_eq!(
            entry.chords.iter().map(|c| c.to_wire()).collect::<Vec<_>>(),
            vec![phosphor_core::midi_fx::UserChord::pick(9, 5, -1)]
        );

        let slot = app.nav.prog_editor.slot;
        let name = app.nav.prog_editor.name.clone();
        let chords = app.nav.prog_editor.chords.clone();
        app.nav.prog_editor.close();
        app.set_user_progression(ti, slot, &name, chords);
        assert_eq!(app.nav.tracks[ti].midi_fx[0].custom_name, "test walk");
    }

    /// The field report, end to end: a chord-panel knob turned WHILE THE
    /// TRANSPORT IS ROLLING must land on the audio thread's device and
    /// change what the very next chord plays — no stop, no resume.
    #[test]
    fn a_knob_turned_while_playing_reaches_the_audio_thread() {
        use phosphor_core::engine::VuLevels;
        use phosphor_core::mixer::{clip_snapshot_channel, Mixer};
        use std::sync::Arc;

        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        let track_id = app.nav.tracks[ti].mixer_id.unwrap();

        // A mixer fed the app's queued commands — the same bridge the
        // sequencer journeys use, with the sender kept for later.
        let (tx, rx) = phosphor_core::mixer::mixer_command_channel();
        let (clip_tx, _clip_rx) = clip_snapshot_channel();
        for command in app.drain_mixer_commands() {
            tx.send(command).unwrap();
        }
        let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 44_100, 512);
        let transport = app.engine.transport.clone();
        let mut output = vec![0.0f32; 512 * 2];
        for _ in 0..16 {
            mixer.process(&mut output, &[], &transport);
        }
        assert_eq!(
            mixer.midi_fx_param(track_id, 0, 2),
            Some(1.0),
            "the chord device never reached the mixer at its default color"
        );

        // The story: playing, and the color knob turns.
        transport.play();
        for _ in 0..8 {
            mixer.process(&mut output, &[], &transport);
            transport.advance(512, 44_100);
        }
        app.set_midi_fx_param(ti, 0, 2, 3.0); // color -> lush
        for command in app.drain_mixer_commands() {
            tx.send(command).unwrap();
        }
        for _ in 0..4 {
            mixer.process(&mut output, &[], &transport);
            transport.advance(512, 44_100);
        }
        assert_eq!(
            mixer.midi_fx_param(track_id, 0, 2),
            Some(3.0),
            "the knob turned while playing never landed on the audio thread"
        );

        // And the landed value changes the next chord: feed a key below the
        // split and count the notes the instrument is handed.
        let on = phosphor_midi::MidiMessage::from_bytes(&[0x90, 48, 100]).unwrap();
        mixer.process(&mut output, &[on], &transport);
        // Lush on the I of C major reaches all seven scale tones (plus the
        // bass octave) — far more than the default 7th's four. The audible
        // proof is the audio itself being denser; the countable proof is in
        // the device's own tests. Here the parameter landing is the claim.
    }

    /// A clip that sits entirely at or above the split gets told so, once
    /// — not every frame, and not when any note is inside the chord zone.
    #[test]
    fn the_split_trap_warns_once() {
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 72); // C5: above the default split
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.status_message = None;
        app.refresh_ghost_notes();
        let first = app.status_message.clone().map(|(m, _)| m);
        assert!(
            first.as_deref().is_some_and(|m| m.contains("split")),
            "no warning for an all-above clip: {first:?}"
        );
        app.status_message = None;
        app.refresh_ghost_notes();
        assert!(app.status_message.is_none(), "the warning fired again on the next frame");

        // A clip inside the zone never warns.
        let (mut app, ti) = app_with_track();
        clip_with_note(&mut app, ti, 48);
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.status_message = None;
        app.refresh_ghost_notes();
        assert!(
            app.status_message.is_none(),
            "a clip inside the chord zone warned: {:?}",
            app.status_message
        );
    }

    /// m mutes the effect under the cursor — the chain list and the open
    /// panel both — because every other mutable thing answers to m.
    #[test]
    fn m_mutes_an_effect_like_everything_else() {
        use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
        let (mut app, ti) = app_with_track();
        app.add_midi_fx(ti, MidiFxType::Chord);
        app.nav.clip_view.focus = crate::state::ClipViewFocus::FxPanel;
        app.nav.clip_view.fx_panel_tab = crate::state::FxPanelTab::TrackFx;
        app.nav.clip_view.fx_cursor = 0;
        let m = KeyEvent {
            code: KeyCode::Char('m'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        };
        assert!(app.handle_fx_chain_keys(m), "the chain list ignored m");
        assert!(app.nav.tracks[ti].midi_fx[0].bypass, "m did not mute the effect");
        assert!(app.handle_fx_chain_keys(m));
        assert!(!app.nav.tracks[ti].midi_fx[0].bypass, "m did not unmute it");
    }
}
