//! A key's own pressure, edited: it belongs to its note, so every edit of
//! the note — moved, transposed, quantized, stretched from either end,
//! copied, deleted, undone, cut by the razor, chased into a render —
//! carries it; the `poly at` lane draws it on the note under the cursor;
//! `X` clears it; and a song keeps it through a save.

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::state::*;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::note_pressure::NotePressure;
    use phosphor_core::EngineConfig;

    /// One bar at 960 to the quarter, four columns of a quarter each.
    const BAR: i64 = 3840;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    /// C4 pressed from 20 to 80 across its first half beat, E4 unpressed
    /// in the third column; the clip open in the roll, a quarter grid.
    fn pressed_song() -> (App, usize) {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        let ti = app.nav.track_cursor;
        let mut c4 = NoteSnapshot::new(60, 100, 0, 480);
        c4.pressure = NotePressure::from_points(vec![(0, 20), (240, 80)]);
        app.nav.tracks[ti].clips.push(Clip::of_notes(0, BAR, vec![c4, NoteSnapshot::new(64, 100, 1920, 480)]));
        app.nav.open_clip_view(ti, 0);
        let pr = &mut app.nav.clip_view.piano_roll;
        pr.grid = GridResolution::Quarter;
        pr.total_beats = 4;
        pr.update_column_count();
        (app, ti)
    }

    /// The pressure the clip plays: (tick, key, value).
    fn pressure(app: &App, ti: usize) -> Vec<(i64, u8, u8)> {
        app.nav.tracks[ti].clips[0]
            .events_for_audio(&phosphor_core::tempo_map::TempoMap::default())
            .iter()
            .filter(|e| phosphor_core::clip::is_key_pressure(e.status))
            .map(|e| (e.tick, e.data1, e.data2))
            .collect()
    }

    fn highlight(app: &mut App, col: usize) {
        let pr = &mut app.nav.clip_view.piano_roll;
        pr.highlight_start = Some(col);
        pr.highlight_end = Some(col);
    }

    #[test]
    fn every_note_edit_carries_its_pressure() {
        let (mut app, ti) = pressed_song();
        assert_eq!(pressure(&app, ti), vec![(0, 60, 20), (240, 60, 80)]);

        // Moved a quarter later, then up a tone: the pressure goes along
        // and onto the new key.
        highlight(&mut app, 0);
        app.move_highlighted_notes(1, 0);
        assert_eq!(pressure(&app, ti), vec![(960, 60, 20), (1200, 60, 80)], "a move left the pressure behind");
        highlight(&mut app, 1);
        app.move_highlighted_notes(0, 2);
        assert_eq!(pressure(&app, ti), vec![(960, 62, 20), (1200, 62, 80)], "a transpose left the pressure on the old key");

        // Played off the grid, quantized back onto it.
        app.nav.tracks[ti].clips[0].notes[0].start_tick = 1010;
        app.nav.card_settings.quantize = phosphor_app::note_tools::Quantize::of_grid(GridResolution::Quarter);
        app.quantize_now();
        assert_eq!(pressure(&app, ti), vec![(960, 62, 20), (1200, 62, 80)], "a quantize left the pressure behind");

        // The end pulled in past a point: it stops playing, and comes back
        // when the end goes out again.
        highlight(&mut app, 1);
        app.stretch_highlighted_notes(-240, true);
        assert_eq!(pressure(&app, ti), vec![(960, 62, 20)]);
        app.stretch_highlighted_notes(240, true);
        assert_eq!(pressure(&app, ti), vec![(960, 62, 20), (1200, 62, 80)], "a stretched note lost its hidden pressure");

        // The front trimmed: the pressure stays where it was in time, and
        // the note starts at the pressure it had there.
        app.stretch_highlighted_notes(120, false);
        assert_eq!(pressure(&app, ti), vec![(1080, 62, 20), (1200, 62, 80)], "a front trim moved the pressure");

        // Copied into the third column: the copy is pressed the same.
        app.yank_selected_notes(Some((1, 1)), None);
        app.paste_selected_notes(2, None);
        let pasted: Vec<_> = pressure(&app, ti).into_iter().filter(|p| p.0 >= 1920).collect();
        assert_eq!(pasted, vec![(2040, 62, 20), (2160, 62, 80)], "a copy came without its pressure");

        // Deleted: its pressure goes with it; undo brings both back.
        let before = pressure(&app, ti);
        app.delete_highlighted_notes(Some((1, 1)), None);
        assert!(pressure(&app, ti).iter().all(|p| p.0 >= 1920), "a deleted note left its pressure playing");
        app.perform_undo();
        assert_eq!(pressure(&app, ti), before, "undo brought the note back without its pressure");
    }

    /// The razor ends a note at the cut and keeps the pressure it had; a
    /// render begun inside a note starts it at the pressure it had there.
    #[test]
    fn a_cut_and_a_chase_keep_the_pressure_in_time() {
        let (app, ti) = pressed_song();
        let clip = &app.nav.tracks[ti].clips[0];
        let (left, right) = clip.cut_at(120, &app.nav.tempo).expect("the cut");
        let left_pressure: Vec<_> = left.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()).iter().filter(|e| e.status == 0xA0).map(|e| (e.tick, e.data2)).collect();
        assert_eq!(left_pressure, vec![(0, 20)], "the left half played pressure past its cut");
        assert!(right.notes.iter().all(|n| n.note != 60), "C4 went on past the cut");

        let span = phosphor_app::render::Span { start: 120, end: BAR, tail: false };
        let fitted = phosphor_app::render::prepare(&app.nav.tracks, span);
        let played: Vec<_> = fitted[ti].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()).iter().filter(|e| e.status == 0xA0).map(|e| (e.tick, e.data2)).collect();
        assert_eq!(played, vec![(120, 20), (240, 80)], "the chased note lost the pressure in force at the start");
    }

    /// The `poly at` lane draws onto the note under the cursor's key,
    /// clears its points, refuses where the key has no note, and `X`
    /// clears every note's pressure.
    #[test]
    fn the_poly_at_lane_draws_on_the_note_under_the_cursor() {
        let (mut app, ti) = pressed_song();
        app.nav.tracks[ti].clips[0].notes[0].duration_ticks = 1920; // C4 across two columns
        let lanes = app.nav.tracks[ti].clips[0].lanes().len();
        let pr = &mut app.nav.clip_view.piano_roll;
        pr.automation_lane = lanes - 1;
        pr.cursor_note = 60;
        pr.column = 1;
        assert!(matches!(app.current_lane(), Some(LaneKind::Control(s)) if s.kind == 0xA0 && s.cc == 60));
        assert_eq!(app.nav.tracks[ti].clips[0].control_value_at_column(AutomationStream::POLY.on_key(60), 1, 4), Some(80));

        app.automation_draw(4);
        assert_eq!(pressure(&app, ti), vec![(0, 60, 20), (240, 60, 80), (960, 60, 84)]);
        app.automation_clear_point();
        assert_eq!(pressure(&app, ti), vec![(0, 60, 20), (240, 60, 80)]);

        // No C4 in the last column: nothing is drawn, and it says why.
        app.nav.clip_view.piano_roll.column = 3;
        app.automation_draw(4);
        assert_eq!(pressure(&app, ti), vec![(0, 60, 20), (240, 60, 80)]);
        assert!(app.live_status().unwrap_or_default().contains("no note here"));

        app.clear_clip_controls();
        assert!(pressure(&app, ti).is_empty(), "X left the key pressure");
        app.perform_undo();
        assert_eq!(pressure(&app, ti).len(), 2, "undo did not bring the pressure back");
    }

    /// Saved and reopened, every note keeps its pressure.
    #[test]
    fn a_notes_pressure_comes_back_from_a_save() {
        let (mut saving, ti) = pressed_song();
        let dir = std::env::temp_dir().join(format!("phosphor-poly-pressure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pressed.phos");
        assert!(saving.do_save(&path.to_string_lossy()));
        let mut reopened = app();
        reopened.do_load(&path.to_string_lossy());
        let track = reopened.nav.tracks.iter().position(|t| t.instrument_type == Some(InstrumentType::Synth)).unwrap();
        assert_eq!(reopened.nav.tracks[track].clips[0].notes, saving.nav.tracks[ti].clips[0].notes);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
