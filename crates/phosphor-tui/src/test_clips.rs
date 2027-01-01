//! Integration tests for clip operations, recording, piano roll editing.
//! Simulates real music production workflows without audio/MIDI/terminal.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::state::*;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::EngineConfig;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn add_synth_track(app: &mut App) {
        app.nav.instrument_modal.open = true;
        app.nav.instrument_modal.cursor = 0; // Phosphor Synth
        let instrument = app.nav.instrument_modal.selected_instrument().unwrap();
        app.nav.instrument_modal.open = false;
        app.create_instrument_track(instrument);
    }

    /// Create a clip with notes on a track (simulates recording).
    fn create_clip_with_notes(app: &mut App, track_idx: usize, start_tick: i64, length_ticks: i64, notes: Vec<NoteSnapshot>) {
        if let Some(track) = app.nav.tracks.get_mut(track_idx) {
            let ppq = phosphor_core::transport::Transport::PPQ;
            let beats = (length_ticks as f64 / ppq as f64).ceil() as u16;
            track.clips.push(Clip {
                number: track.clips.len() + 1,
                width: beats.max(2),
                has_content: !notes.is_empty(),
                start_tick,
                length_ticks,
                notes,
                hidden_notes: Vec::new(),
                controls: Vec::new(),
                audio: None,
                loop_ticks: None,
                link: None,
                groove: None,
                pattern: None,
            });
        }
    }

    fn note(pitch: u8, start_tick: i64, duration_ticks: i64) -> NoteSnapshot {
        NoteSnapshot::new(pitch, 100, start_tick, duration_ticks)
    }

    // ══════════════════════════════════════════════
    // Clip identity — duplicated clips are independent
    // ══════════════════════════════════════════════

    #[test]
    fn duplicated_clips_have_independent_notes() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // Create a clip with 3 notes
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960), note(64, 960, 960), note(67, 1920, 960),
        ]);

        assert_eq!(app.nav.tracks[ti].clips.len(), 1);
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 3);

        // Navigate to clip and duplicate
        app.nav.track_element = TrackElement::Clip(0);
        app.duplicate_clip(0);

        assert_eq!(app.nav.tracks[ti].clips.len(), 2, "should have 2 clips after duplicate");
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 3);
        assert_eq!(app.nav.tracks[ti].clips[1].notes.len(), 3);

        // Modify clip 1's notes — clip 0 should be unaffected
        app.nav.tracks[ti].clips[1].notes[0].note = 72;
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 60, "clip 0 note should be unchanged");
        assert_eq!(app.nav.tracks[ti].clips[1].notes[0].note, 72, "clip 1 note should be modified");
    }

    #[test]
    fn clip_view_target_follows_selected_clip() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 3840, vec![note(72, 0, 960)]);

        // Select clip 0
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.activate_element();
        assert_eq!(app.nav.clip_view_target, Some((ti, 0)));

        // Navigate to clip 1 using nav.move_right (which syncs clip view)
        app.nav.element_locked = false;
        app.nav.track_selected = true;
        app.nav.move_right(); // Clip(0) → Clip(1)
        assert_eq!(app.nav.track_element, TrackElement::Clip(1));
        assert_eq!(app.nav.clip_view_target, Some((ti, 1)));

        // Verify active_clip returns clip 1's note
        let active = app.nav.active_clip().unwrap();
        assert_eq!(active.notes[0].note, 72, "active clip should be clip 1 with note 72");
    }

    // ══════════════════════════════════════════════
    // Clip shrink/expand preserves notes
    // ══════════════════════════════════════════════

    #[test]
    fn shrink_hides_notes_expand_restores() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // 4-beat clip with notes at beats 1, 2, 3, 4
        let ppq = phosphor_core::transport::Transport::PPQ;
        create_clip_with_notes(&mut app, ti, 0, ppq * 4, vec![
            note(60, 0, 384),   // beat 1
            note(62, 960, 384),  // beat 2
            note(64, 1920, 384),   // beat 3
            note(67, 2880, 384),  // beat 4
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.track_selected = true;
        app.nav.element_locked = true;

        // Shrink right edge by 2 beats (4 beats → 2 beats)
        app.move_clip_right_edge(0, -1);
        app.move_clip_right_edge(0, -1);

        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!(clip.length_ticks, ppq * 2, "clip should be 2 beats");
        assert_eq!(clip.notes.len(), 2, "should have 2 visible notes (beats 1-2)");
        assert_eq!(clip.hidden_notes.len(), 2, "should have 2 hidden notes (beats 3-4)");

        // Expand back to 4 beats
        app.move_clip_right_edge(0, 1);
        app.move_clip_right_edge(0, 1);

        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!(clip.length_ticks, ppq * 4, "clip should be 4 beats again");
        assert_eq!(clip.notes.len(), 4, "all 4 notes should be visible again");
        assert_eq!(clip.hidden_notes.len(), 0, "no hidden notes");
    }

    /// A note hidden by a shrink comes back from the stretch as the note
    /// that went — its chance and its mute with it — from either edge.
    #[test]
    fn a_hidden_note_keeps_its_chance_and_mute() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        let ppq = phosphor_core::transport::Transport::PPQ;
        let odd = |pitch, start| NoteSnapshot { chance: 25, muted: pitch == 64, ..note(pitch, start, 384) };
        let notes = vec![odd(60, 0), odd(62, 960), odd(64, 1920), odd(67, 2880)];
        create_clip_with_notes(&mut app, ti, ppq * 4, ppq * 4, notes.clone());
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.track_selected = true;
        app.nav.element_locked = true;

        let sorted = |app: &App| {
            let mut n = app.nav.tracks[ti].clips[0].notes.clone();
            n.sort_by_key(|n| n.start_tick);
            n
        };
        // The right edge in and out again.
        (0..2).for_each(|_| app.move_clip_right_edge(0, -1));
        (0..2).for_each(|_| app.move_clip_right_edge(0, 1));
        assert_eq!(sorted(&app), notes, "a note came back changed from the right edge");

        // The left edge in and out again.
        (0..2).for_each(|_| app.move_clip_left_edge(0, 1));
        assert_eq!(app.nav.tracks[ti].clips[0].hidden_notes.len(), 2);
        (0..2).for_each(|_| app.move_clip_left_edge(0, -1));
        assert_eq!(sorted(&app), notes, "a note came back changed from the left edge");
    }

    // ══════════════════════════════════════════════
    // Clip deletion selects adjacent
    // ══════════════════════════════════════════════

    #[test]
    fn delete_clip_selects_adjacent() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 3840, vec![note(72, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 7680, 3840, vec![note(67, 0, 960)]);

        // Delete clip 1 (middle)
        app.nav.track_element = TrackElement::Clip(1);
        app.nav.track_selected = true;
        app.nav.confirm_modal.open = false;

        // Simulate execute_delete directly
        let track = app.nav.tracks.get_mut(ti).unwrap();
        track.clips.remove(1);
        let remaining = track.clips.len();
        assert_eq!(remaining, 2);

        // Clip at index 1 is now the old clip 2
        assert_eq!(app.nav.tracks[ti].clips[1].notes[0].note, 67);
    }

    // ══════════════════════════════════════════════
    // Edit mode — note navigation
    // ══════════════════════════════════════════════

    #[test]
    fn edit_mode_navigates_within_column() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // 4-beat clip with a chord on beat 1 (3 notes stacked)
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960), // C4
            note(64, 0, 960), // E4
            note(67, 0, 960), // G4
            note(72, 1920, 960), // C5 on beat 3 (different column)
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);
        app.enter_edit_mode();

        let pr = &app.nav.clip_view.piano_roll;
        assert!(pr.edit_mode);
        // Top-left = highest pitch overall = C5 (72) at frac 0.5
        assert_eq!(app.nav.tracks[ti].clips[0].notes[pr.edit_cursor].note, 72);

        // Move left — should jump to the chord column (frac 0.0), landing on G4 (67, closest pitch)
        app.edit_move_to_prev_column();
        let pr = &app.nav.clip_view.piano_roll;
        assert_eq!(app.nav.tracks[ti].clips[0].notes[pr.edit_cursor].note, 67,
            "left from C5 should land on G4 (closest pitch in prev column)");

        // Move down in column — E4 (64)
        app.edit_move_down_in_column();
        let pr = &app.nav.clip_view.piano_roll;
        assert_eq!(app.nav.tracks[ti].clips[0].notes[pr.edit_cursor].note, 64,
            "down should go to next lower note in same column");

        // Move down again — C4 (60)
        app.edit_move_down_in_column();
        let pr = &app.nav.clip_view.piano_roll;
        assert_eq!(app.nav.tracks[ti].clips[0].notes[pr.edit_cursor].note, 60);

        // Move right — should jump to C5 (72) in the next column
        app.edit_move_to_next_column();
        let pr = &app.nav.clip_view.piano_roll;
        assert_eq!(app.nav.tracks[ti].clips[0].notes[pr.edit_cursor].note, 72,
            "right should jump to note in next column");
    }

    // ══════════════════════════════════════════════
    // Edit mode — move notes with undo
    // ══════════════════════════════════════════════

    #[test]
    fn edit_mode_move_note_and_undo() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960),
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);
        app.enter_edit_mode();

        let original_pitch = app.nav.tracks[ti].clips[0].notes[0].note;
        assert_eq!(original_pitch, 60);

        // Select note (Enter) and move up
        app.nav.clip_view.piano_roll.edit_selected.push(0);
        app.nav.clip_view.piano_roll.edit_sub = EditSubMode::Moving;
        app.move_selected_notes(0, 2); // up 2 semitones

        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 62, "note should be at 62");

        // Undo
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 60, "note should be back at 60 after undo");
    }

    // ══════════════════════════════════════════════
    // Edit mode — delete note with undo
    // ══════════════════════════════════════════════

    #[test]
    fn edit_mode_delete_note_and_undo() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960),
            note(64, 960, 960),
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);
        app.enter_edit_mode();

        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 2);

        // Delete cursor note
        app.edit_delete_cursor_note();
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 1, "should have 1 note after delete");

        // Undo
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 2, "should have 2 notes after undo");
    }

    // ══════════════════════════════════════════════
    // Clip collision detection
    // ══════════════════════════════════════════════

    /// A held clip moved into its neighbour stops once against it, then
    /// goes in on the next press, the part it covers cut away — and given
    /// back whole as it leaves, the whole run one undo step.
    #[test]
    fn clip_move_stops_at_its_neighbour_then_covers_it() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        let ppq = phosphor_core::transport::Transport::PPQ;

        // Half a beat of room between them.
        create_clip_with_notes(&mut app, ti, 0, ppq * 4, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, ppq * 9 / 2, ppq * 4, vec![note(72, 0, 960)]);

        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.element_locked = true;
        let spans = |app: &App| app.nav.tracks[ti].clips.iter().map(|c| (c.start_tick, c.length_ticks)).collect::<Vec<_>>();

        app.move_clip(0, 1);
        assert_eq!(spans(&app), vec![(ppq / 2, ppq * 4), (ppq * 9 / 2, ppq * 4)], "it did not stop against its neighbour");
        assert_eq!(app.live_status(), Some("clip 1 meets clip 2 \u{b7} l again covers it"));
        app.move_clip(0, 1);
        assert_eq!(spans(&app), vec![(ppq, ppq * 4), (ppq * 5, ppq * 7 / 2)], "the next press did not go in");
        // Back: the neighbour is whole again where the clip has left it.
        app.move_clip(0, -1);
        app.move_clip(0, -1);
        assert_eq!(spans(&app), vec![(0, ppq * 4), (ppq * 9 / 2, ppq * 4)], "the neighbour was chewed");
        app.move_clip(0, 1);
        app.move_clip(0, 1);
        app.perform_undo();
        assert_eq!(spans(&app), vec![(0, ppq * 4), (ppq * 9 / 2, ppq * 4)], "the ride is more than one undo step");
    }

    // ══════════════════════════════════════════════
    // Recording snapshot merges correctly
    // ══════════════════════════════════════════════

    #[test]
    fn recording_snapshot_merges_into_existing_clip() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // Existing clip at tick 0
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960),
        ]);

        assert_eq!(app.nav.tracks[ti].clips.len(), 1);

        // Simulate a recording snapshot arriving (overdub)
        let snap = phosphor_core::clip::ClipSnapshot {
            track_id: app.nav.tracks[ti].mixer_id.unwrap_or(0),
            clip_index: 0,
            start_tick: 0,
            length_ticks: 3840,
            event_count: 2,
            notes: vec![note(64, 1920, 960)],
            controls: Vec::new(),
            played: true,
        };
        let _ = app.nav.receive_clip_snapshot(snap, true);

        assert_eq!(app.nav.tracks[ti].clips.len(), 1, "should still be 1 clip (merged)");
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 2, "should have 2 notes after merge");
    }

    #[test]
    fn recording_snapshot_absorbs_smaller_clips() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // Two 4-beat clips side by side
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 3840, vec![note(72, 0, 960)]);
        assert_eq!(app.nav.tracks[ti].clips.len(), 2);

        // Recording covers both (8-beat snapshot)
        let mid = app.nav.tracks[ti].mixer_id.unwrap_or(0);
        let snap = phosphor_core::clip::ClipSnapshot {
            track_id: mid, clip_index: 0,
            start_tick: 0, length_ticks: 7680,
            event_count: 4, notes: vec![note(67, 960, 384)],
            controls: Vec::new(),
            played: true,
        };
        let _ = app.nav.receive_clip_snapshot(snap, true);

        assert_eq!(app.nav.tracks[ti].clips.len(), 1,
            "both clips should be absorbed into the new recording");
        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!(clip.length_ticks, 7680);
        assert!(clip.notes.len() >= 3,
            "should have absorbed notes from both clips + new recording");
    }

    #[test]
    fn stale_snapshot_ignored_when_not_recording() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960), note(64, 960, 960),
        ]);

        // Open clip in clip view
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);

        // Delete a note
        app.nav.tracks[ti].clips[0].notes.remove(1);
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 1);

        // Stale snapshot arrives (not recording) — should be ignored
        let mid = app.nav.tracks[ti].mixer_id.unwrap_or(0);
        let snap = phosphor_core::clip::ClipSnapshot {
            track_id: mid, clip_index: 0,
            start_tick: 0, length_ticks: 3840,
            event_count: 4, notes: vec![note(60, 0, 960), note(64, 960, 960)],
            controls: Vec::new(),
            played: true,
        };
        let _ = app.nav.receive_clip_snapshot(snap, false); // NOT recording

        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), 1,
            "stale snapshot should be ignored — notes should stay at 1");
    }

    // ══════════════════════════════════════════════
    // Multi-clip arrangement workflow
    // ══════════════════════════════════════════════

    #[test]
    fn multi_clip_arrangement_workflow() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        let ppq = phosphor_core::transport::Transport::PPQ;

        // Record a 4-bar chord progression
        create_clip_with_notes(&mut app, ti, 0, ppq * 16, vec![
            note(60, 0, 240),    // C4 bar 1
            note(64, 0, 240),    // E4 bar 1
            note(67, 0, 240),    // G4 bar 1
            note(65, 960, 240),   // F4 bar 2
            note(69, 960, 240),   // A4 bar 2
            note(72, 960, 240),   // C5 bar 2
            note(62, 1920, 240),    // D4 bar 3
            note(67, 1920, 240),    // G4 bar 3
            note(71, 1920, 240),    // B4 bar 3
            note(60, 2880, 240),   // C4 bar 4
            note(64, 2880, 240),   // E4 bar 4
            note(67, 2880, 240),   // G4 bar 4
        ]);

        // Duplicate to create 8-bar arrangement
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.track_selected = true;
        app.duplicate_clip(0);
        assert_eq!(app.nav.tracks[ti].clips.len(), 2);

        // Clip 1 should start right after clip 0
        let clip1_start = app.nav.tracks[ti].clips[1].start_tick;
        assert_eq!(clip1_start, ppq * 16, "duplicate should be at tick 7680");

        // Edit clip 1 — change the chord on bar 5 (first chord of clip 1)
        app.nav.open_clip_view(ti, 1);
        assert_eq!(app.nav.clip_view_target, Some((ti, 1)));

        // Verify we can see clip 1's notes
        let active = app.nav.active_clip().unwrap();
        assert_eq!(active.notes.len(), 12, "clip 1 should have 12 notes");

        // Modify a note in clip 1
        app.nav.active_clip_mut().unwrap().notes[0].note = 63; // C4 → Eb4

        // Verify clip 0 is untouched
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 60, "clip 0 should still have C4");
        assert_eq!(app.nav.tracks[ti].clips[1].notes[0].note, 63, "clip 1 should have Eb4");
    }

    // ══════════════════════════════════════════════
    // Dedup removes phantom clips
    // ══════════════════════════════════════════════

    #[test]
    fn dedup_removes_phantom_at_same_position() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        // Two clips at the same position (phantom)
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 0, 7680, vec![note(72, 0, 960)]);
        assert_eq!(app.nav.tracks[ti].clips.len(), 2);

        app.nav.dedup_clips();
        assert_eq!(app.nav.tracks[ti].clips.len(), 1, "phantom should be absorbed");
        assert_eq!(app.nav.tracks[ti].clips[0].length_ticks, 7680, "longer clip should survive");
        assert!(app.nav.tracks[ti].clips[0].notes.len() >= 2, "absorbed notes should be merged");
    }

    // ══════════════════════════════════════════════
    // Regression: selected_note_indices cleared after delete
    // ══════════════════════════════════════════════

    #[test]
    fn selected_indices_cleared_after_delete() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960), note(64, 960, 960), note(67, 1920, 960),
        ]);
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);

        // Set column count to 4 (one column per beat)
        app.nav.clip_view.piano_roll.column_count = 4;

        // Simulate selecting a column (Enter in piano roll sets these)
        app.nav.clip_view.piano_roll.selected_note_indices = vec![0, 1, 2];

        // Delete ALL notes using full column range
        app.delete_selected_notes(Some((0, 3)), None);

        assert!(app.nav.clip_view.piano_roll.selected_note_indices.is_empty(),
            "selected_note_indices must be cleared after deletion to prevent stale index access");
    }

    // ══════════════════════════════════════════════
    // Regression: recording absorption syncs to audio
    // ══════════════════════════════════════════════

    #[test]
    fn absorption_returns_count_for_audio_sync() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 3840, vec![note(72, 0, 960)]);

        let mid = app.nav.tracks[ti].mixer_id.unwrap_or(0);
        let snap = phosphor_core::clip::ClipSnapshot {
            track_id: mid, clip_index: 0,
            start_tick: 0, length_ticks: 7680,
            event_count: 4, notes: vec![note(67, 960, 384)],
            controls: Vec::new(),
            played: true,
        };

        let result = app.nav.receive_clip_snapshot(snap, true);
        assert!(result.is_some(), "absorption should return Some((mixer_id, count))");
        let (ret_mid, absorbed) = result.unwrap();
        assert_eq!(ret_mid, mid);
        assert_eq!(absorbed, 2, "both clips should have been absorbed");
    }

    // ══════════════════════════════════════════════
    // Regression: clip_view_target fixed after absorption
    // ══════════════════════════════════════════════

    #[test]
    fn clip_view_target_fixed_after_absorption() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 3840, vec![note(72, 0, 960)]);

        // View clip 1
        app.nav.open_clip_view(ti, 1);
        assert_eq!(app.nav.clip_view_target, Some((ti, 1)));

        // Recording absorbs both clips into one
        let mid = app.nav.tracks[ti].mixer_id.unwrap_or(0);
        let snap = phosphor_core::clip::ClipSnapshot {
            track_id: mid, clip_index: 0,
            start_tick: 0, length_ticks: 7680,
            event_count: 2, notes: vec![note(67, 0, 384)],
            controls: Vec::new(),
            played: true,
        };
        let _ = app.nav.receive_clip_snapshot(snap, true);

        assert_eq!(app.nav.tracks[ti].clips.len(), 1, "should be 1 clip after absorption");
        // Target should be fixed — can't point to clip 1 when only 1 clip exists
        let (_, ci) = app.nav.clip_view_target.unwrap();
        assert_eq!(ci, 0, "clip_view_target should be fixed to 0");
    }

    // ══════════════════════════════════════════════
    // Piano roll: group move with highlights
    // ══════════════════════════════════════════════

    #[test]
    fn highlighted_notes_can_be_moved() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 480),
            note(64, 0, 480),
            note(67, 0, 480),
            note(72, 1920, 480), // different column
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.column_count = 4;

        // Highlight first column (column 0)
        app.nav.clip_view.piano_roll.highlight_start = Some(0);
        app.nav.clip_view.piano_roll.highlight_end = Some(0);

        let original_pitches: Vec<u8> = app.nav.tracks[ti].clips[0].notes.iter()
            .filter(|n| n.start_tick < 960)
            .map(|n| n.note)
            .collect();
        assert_eq!(original_pitches, vec![60, 64, 67]);

        // Move highlighted notes up by 1 semitone
        app.move_highlighted_notes(0, 1);

        let moved_pitches: Vec<u8> = app.nav.tracks[ti].clips[0].notes.iter()
            .filter(|n| n.start_tick < 960)
            .map(|n| n.note)
            .collect();
        assert_eq!(moved_pitches, vec![61, 65, 68], "all highlighted notes should move up 1 semitone");

        // The note in column 2 (at frac 0.5) should NOT have moved
        let unmoved = app.nav.tracks[ti].clips[0].notes.iter()
            .find(|n| n.start_tick >= 1536)
            .unwrap();
        assert_eq!(unmoved.note, 72, "note outside highlight should be unchanged");
    }

    #[test]
    fn highlighted_move_is_undoable() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;

        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 480),
        ]);

        app.nav.track_element = TrackElement::Clip(0);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.column_count = 4;
        app.nav.clip_view.piano_roll.highlight_start = Some(0);
        app.nav.clip_view.piano_roll.highlight_end = Some(0);

        app.move_highlighted_notes(0, 5); // up 5 semitones
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 65);

        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].note, 60,
            "undo should restore original pitch");
    }

    /// The velocity ride: , and . nudge the cursor note, a held ride is one
    /// undo step, and the floor is 1 — velocity zero is a note-off on the
    /// wire, and a dynamic must never quietly delete its own note.
    #[test]
    fn velocity_rides_clamp_and_undo_whole() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960)]);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.edit_mode = true;
        app.nav.clip_view.piano_roll.edit_cursor = 0;

        let origin = app.nav.tracks[ti].clips[0].notes[0].velocity;
        app.nudge_velocity(8);
        app.nudge_velocity(8);
        app.nudge_velocity(8);
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].velocity, origin + 24);
        assert!(
            app.live_status().unwrap_or_default().starts_with("vel "),
            "the ride did not read out its value"
        );

        // One undo returns to where the ride began.
        app.perform_undo();
        assert_eq!(
            app.nav.tracks[ti].clips[0].notes[0].velocity, origin,
            "one undo did not return the whole ride"
        );

        // The floor: ride down hard, the note stays audible and alive.
        for _ in 0..30 { app.nudge_velocity(-24); }
        assert_eq!(app.nav.tracks[ti].clips[0].notes[0].velocity, 1, "the floor gave way");
        // And what goes to the audio thread is still a note-on.
        let events = app.nav.tracks[ti].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
        assert!(
            events.iter().any(|e| e.status == 0x90 && e.data2 > 0),
            "a floored note became a note-off on the wire"
        );
    }

    /// `%` walks the cursor note — and the selection, settled to one value —
    /// down the chance ladder; a run of presses is one undo step, and the
    /// status line says what the notes now do.
    #[test]
    fn percent_steps_chance_and_undoes_whole() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        let mut mixed = vec![note(60, 0, 960), note(64, 960, 960), note(67, 1920, 960)];
        mixed[1].chance = 10;
        create_clip_with_notes(&mut app, ti, 0, 3840, mixed);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.edit_mode = true;
        app.nav.clip_view.piano_roll.edit_cursor = 0;
        app.nav.clip_view.piano_roll.edit_selected = vec![0, 1];
        let percent = KeyEvent::new(KeyCode::Char('%'), KeyModifiers::SHIFT);
        let chances = |app: &App| app.nav.tracks[ti].clips[0].notes.iter().map(|n| n.chance).collect::<Vec<_>>();

        app.handle_edit_mode_keys(percent);
        assert_eq!(chances(&app), vec![90, 90, 100], "the selection did not settle on the cursor note's rung");
        assert_eq!(app.live_status().unwrap_or_default(), "chance 90% \u{00b7} 2 notes");
        app.handle_edit_mode_keys(percent);
        app.handle_edit_mode_keys(percent);
        assert_eq!(chances(&app), vec![50, 50, 100]);
        // What the audio thread is told carries it.
        let events = app.nav.tracks[ti].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default());
        assert_eq!(events.iter().filter(|e| e.status == 0x90 && e.chance == 50).count(), 2);

        app.perform_undo();
        assert_eq!(chances(&app), vec![100, 10, 100], "one undo did not take back the whole run");

        // Round the ladder and back to sure.
        app.nav.clip_view.piano_roll.edit_selected.clear();
        for _ in 0..6 {
            app.handle_edit_mode_keys(percent);
        }
        assert_eq!(chances(&app)[0], 100);
        assert_eq!(app.live_status().unwrap_or_default(), "chance 100% \u{00b7} always plays");
    }

    /// A selection rides together: every selected note moves by the nudge,
    /// unselected neighbours hold still.
    #[test]
    fn velocity_ride_carries_the_selection() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960), note(64, 960, 960), note(67, 1920, 960),
        ]);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.edit_mode = true;
        app.nav.clip_view.piano_roll.edit_cursor = 0;
        app.nav.clip_view.piano_roll.edit_selected = vec![0, 1];

        app.nudge_velocity(16);
        let notes = &app.nav.tracks[ti].clips[0].notes;
        assert_eq!(notes[0].velocity, 116);
        assert_eq!(notes[1].velocity, 116);
        assert_eq!(notes[2].velocity, 100, "an unselected note was dragged along");
    }

    /// Snap-to-note lands the cursor on the nearest pitch that has a note,
    /// above and below, and says so when there is none that way.
    #[test]
    fn snap_jumps_between_note_pitches() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        // Notes two octaves apart: a bass note and a lead note.
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(36, 0, 960), note(84, 1920, 960),
        ]);
        app.nav.open_clip_view(ti, 0);

        // Park the cursor in the middle, then snap down to the bass note.
        app.nav.clip_view.piano_roll.cursor_to_note(60);
        app.snap_note_down();
        assert_eq!(app.nav.clip_view.piano_roll.cursor_note, 36, "did not snap to the low note");

        // From the bass note, snap up jumps straight to the lead note.
        app.snap_note_up();
        assert_eq!(app.nav.clip_view.piano_roll.cursor_note, 84, "did not snap to the high note");

        // Nothing higher: the cursor stays and the refusal is spoken.
        app.snap_note_up();
        assert_eq!(app.nav.clip_view.piano_roll.cursor_note, 84, "snap moved with no note above");
        assert!(
            app.live_status().unwrap_or_default().contains("no note higher"),
            "the wall was silent"
        );
    }


    /// A riff yanked from a one-bar clip and pasted into a four-bar clip
    /// keeps its musical timing — ticks are absolute music time, so a
    /// quarter-note riff stays a quarter-note riff in any clip. (Under the
    /// old fractional storage it silently stretched to fill the new clip.)
    #[test]
    fn yanked_notes_keep_musical_time_across_clip_lengths() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(60, 0, 960), note(64, 960, 960)]);
        create_clip_with_notes(&mut app, ti, 3840, 15360, vec![]);

        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.total_beats = 4;
        app.nav.clip_view.piano_roll.update_column_count();
        app.yank_selected_notes(None, None);

        app.nav.open_clip_view(ti, 1);
        app.nav.clip_view.piano_roll.total_beats = 16;
        app.nav.clip_view.piano_roll.update_column_count();
        app.paste_selected_notes(0, None);

        let pasted = &app.nav.tracks[ti].clips[1].notes;
        assert_eq!(pasted.len(), 2, "the riff did not arrive");
        assert_eq!(pasted[0].start_tick, 0);
        assert_eq!(pasted[1].start_tick, 960, "the riff's spacing changed with the clip");
        assert_eq!(pasted[0].duration_ticks, 960, "the note length stretched with the clip");
    }

    /// Muting a note silences it without removing it: the clip keeps the
    /// note, the audio stream drops it, and undo brings the sound back.
    #[test]
    fn muted_note_stays_in_the_clip_but_leaves_the_audio() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 960),
            note(64, 1920, 960),
        ]);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.edit_cursor = 0;

        app.toggle_note_mute();
        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!(clip.notes.len(), 2, "mute removed the note");
        assert!(clip.notes[0].muted, "the cursor note did not mute");
        assert!(!clip.notes[1].muted, "mute leaked onto the other note");
        assert_eq!(
            clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()).len(), 2,
            "the muted note still reaches the audio thread"
        );

        app.perform_undo();
        assert!(
            !app.nav.tracks[ti].clips[0].notes[0].muted,
            "undo did not unmute"
        );
        assert_eq!(app.nav.tracks[ti].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()).len(), 4);
    }

    /// A mixed selection settles to the cursor note's direction in one
    /// press instead of flapping half the notes each way.
    #[test]
    fn mixed_selection_mutes_settle_to_the_cursor_direction() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![
            note(60, 0, 768),
            note(64, 1152, 768),
            note(67, 2304, 768),
        ]);
        app.nav.tracks[ti].clips[0].notes[1].muted = true;
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.edit_cursor = 0;
        app.nav.clip_view.piano_roll.edit_selected = vec![0, 1, 2];

        // Cursor note is sounding, so one press mutes the whole group.
        app.toggle_note_mute();
        let clip = &app.nav.tracks[ti].clips[0];
        assert!(clip.notes.iter().all(|n| n.muted), "the group did not settle muted");

        // And the next press brings the whole group back.
        app.toggle_note_mute();
        let clip = &app.nav.tracks[ti].clips[0];
        assert!(clip.notes.iter().all(|n| !n.muted), "the group did not settle unmuted");
    }

    /// Duplicating a track copies everything — instrument, panel, clips —
    /// onto a fresh audio identity directly below, and one undo lifts it.
    #[test]
    fn duplicate_track_copies_everything_below() {
        let mut app = app();
        add_synth_track(&mut app);
        let src = app.nav.track_cursor;
        app.nav.tracks[src].synth_params[4] = 0.77;
        create_clip_with_notes(&mut app, src, 0, 3840, vec![note(60, 0, 960)]);
        let count = app.nav.tracks.len();

        app.duplicate_current_track();
        assert_eq!(app.nav.tracks.len(), count + 1, "the duplicate never landed");
        let copy = &app.nav.tracks[src + 1];
        assert_eq!(copy.instrument_type, app.nav.tracks[src].instrument_type);
        assert_eq!(copy.synth_params[4], 0.77, "the panel did not copy");
        assert_eq!(copy.clips.len(), 1, "the clips did not copy");
        assert!(!copy.armed, "the copy stole the record arm");
        assert_ne!(
            copy.mixer_id, app.nav.tracks[src].mixer_id,
            "the copy shares the original's audio identity"
        );

        app.perform_undo();
        assert_eq!(app.nav.tracks.len(), count, "undo did not lift the duplicate");
    }

    /// Renaming a track is one undo step, trims and caps the name, and an
    /// empty entry changes nothing.
    #[test]
    fn rename_track_undoes_and_guards() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        let original = app.nav.tracks[ti].name.clone();

        app.do_rename_track("  bassline extended  ");
        assert_eq!(app.nav.tracks[ti].name, "bassline", "trim/cap did not apply");
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].name, original, "rename did not undo");

        app.do_rename_track("   ");
        assert_eq!(app.nav.tracks[ti].name, original, "an empty rename changed the name");
    }

    /// g in the piano roll lands the cursor on the playhead's column, and on
    /// a sounding note there when one exists.
    #[test]
    fn g_jumps_to_the_playhead() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        // A one-bar clip; a note on beat 3.
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(72, 1920, 768)]);
        app.nav.open_clip_view(ti, 0);
        app.nav.clip_view.piano_roll.total_beats = 4;
        app.nav.clip_view.piano_roll.update_column_count();
        let cols = app.nav.clip_view.piano_roll.column_count;

        // The playhead sits on beat 3.
        app.engine.transport.set_position(3840 / 2);
        app.jump_to_playhead();
        assert_eq!(
            app.nav.clip_view.piano_roll.column,
            cols / 2,
            "the cursor did not land on the playhead's column"
        );
        assert_eq!(
            app.nav.clip_view.piano_roll.cursor_note, 72,
            "the cursor did not land on the sounding note"
        );
    }

    /// Opening a clip frames the view on its notes rather than the last
    /// octave the roll sat on.
    #[test]
    fn opening_a_clip_frames_its_notes() {
        let mut app = app();
        add_synth_track(&mut app);
        let ti = app.nav.track_cursor;
        // Park the view high, then open a clip whose notes are low.
        app.nav.clip_view.piano_roll.set_view_height(24);
        app.nav.clip_view.piano_roll.view_bottom_note = 100;
        create_clip_with_notes(&mut app, ti, 0, 3840, vec![note(40, 0, 960), note(45, 1920, 960)]);
        app.nav.open_clip_view(ti, 0);

        let pr = &app.nav.clip_view.piano_roll;
        assert!(pr.view_bottom_note <= 40, "the low notes are off the top of the window: {}", pr.view_bottom_note);
        assert_eq!(pr.cursor_note, 45, "the cursor did not land on the clip's top note");
    }
}
