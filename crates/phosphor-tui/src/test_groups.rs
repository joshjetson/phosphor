//! Groups, driven through the real App with the real keys: tracks
//! selected with Shift+J, grouped with `g`, folded with `f`, ungrouped
//! with `G`, undone and redone — and what reaches the engine, the screen
//! and the session file.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{FxInstance, FxType, InstrumentType};
    use crate::test_support::{press, press_ctrl, press_shift, screen};

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// Three synth tracks, the cursor on the first.
    fn three_tracks() -> App {
        let mut app = app();
        for _ in 0..3 {
            app.create_instrument_track(InstrumentType::Synth);
        }
        app.nav.track_selected = false;
        app.nav.focused_pane = crate::state::Pane::Tracks;
        app.nav.track_cursor = 0;
        app
    }

    fn groups(app: &App) -> Vec<(usize, usize)> {
        (0..app.nav.tracks.len())
            .filter(|&i| app.nav.tracks[i].is_group())
            .map(|i| (i, app.nav.group_members(i).len()))
            .collect()
    }

    /// Shift+J twice and g: a group above the three, the engine told; one
    /// u takes it away, Ctrl+R brings it back.
    #[test]
    fn g_groups_the_selection_and_undo_takes_it_away() {
        let mut app = three_tracks();
        let _ = app.drain_mixer_commands();
        press_shift(&mut app, 'J');
        press_shift(&mut app, 'J');
        assert_eq!(app.nav.track_selection(), (0, 2));
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(groups(&app), vec![(0, 3)]);
        assert!(status(&app).starts_with("group 1 \u{00b7} 3 tracks play through it"), "{}", status(&app));
        let id = app.nav.tracks[0].mixer_id.unwrap();
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::AddTrack { kind: phosphor_core::project::TrackKind::Group, .. })));
        let joined = sent.iter().filter(|c| matches!(c, MixerCommand::SetGroup { group: Some(g), .. } if *g == id)).count();
        assert_eq!(joined, 3, "the engine was not told the three tracks are in it");
        assert!(screen(&app, 120, 30).contains("group 1 \u{00b7} 3 tracks"));

        press(&mut app, KeyCode::Char('u'));
        assert!(groups(&app).is_empty(), "u did not take the group away");
        assert!(app.nav.tracks.iter().all(|t| t.group.is_none()));
        let sent = app.drain_mixer_commands();
        assert!(sent.iter().any(|c| matches!(c, MixerCommand::RemoveTrack { track_id } if *track_id == id)));

        press_ctrl(&mut app, 'r');
        assert_eq!(groups(&app), vec![(0, 3)], "redo did not group them again");
    }

    /// f folds the group's tracks away and the cursor walks past them; f
    /// again shows them.
    #[test]
    fn f_folds_and_unfolds() {
        let mut app = three_tracks();
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        app.nav.track_cursor = 2;
        press(&mut app, KeyCode::Char('f'));
        assert!(app.nav.tracks[0].folded);
        assert_eq!(app.nav.track_cursor, 0, "the cursor was left on a hidden row");
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.track_cursor, 3, "j walked into the folded group");
        assert!(screen(&app, 120, 30).contains("\u{25B8} group 1"));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(status(&app), "not in a group \u{00b7} g groups tracks, f folds them");
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('f'));
        assert!(!app.nav.tracks[0].folded);
    }

    /// G takes the group away at once when it has no effects, asks when it
    /// has; either way u brings it back.
    #[test]
    fn g_capital_ungroups_and_asks_when_effects_would_go() {
        let mut app = three_tracks();
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        app.nav.track_cursor = 1;
        press(&mut app, KeyCode::Char('G'));
        assert!(groups(&app).is_empty());
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(groups(&app), vec![(0, 2)]);

        app.nav.tracks[0].fx_chain = vec![FxInstance::new(FxType::Reverb, phosphor_app::fx::default_params(FxType::Reverb))];
        press(&mut app, KeyCode::Char('G'));
        assert!(app.nav.confirm_modal.open, "G did not ask about the effects");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(groups(&app), vec![(0, 2)], "no still ungrouped");
        press(&mut app, KeyCode::Char('G'));
        press(&mut app, KeyCode::Char('y'));
        assert!(groups(&app).is_empty());
    }

    /// A group cannot hold a group or the buses; arming and deleting it
    /// say what to do instead.
    #[test]
    fn what_a_group_refuses_it_says() {
        let mut app = three_tracks();
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(groups(&app), vec![(0, 1)]);
        app.nav.track_cursor = 0;
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        assert!(status(&app).starts_with("a group cannot hold a group"), "{}", status(&app));
        press(&mut app, KeyCode::Esc);
        app.nav.track_cursor = 0;
        press(&mut app, KeyCode::Char('r'));
        assert!(!app.nav.tracks[0].armed, "a group armed");
        app.handle_delete_request();
        assert!(!app.nav.confirm_modal.open);
        assert_eq!(status(&app), "G takes the group away \u{00b7} its tracks stay");
    }

    /// Saved and opened again: the group, what it holds, its fader and its
    /// fold. A song without one writes nothing new.
    #[test]
    fn a_group_is_kept_with_the_song() {
        let dir = std::env::temp_dir().join(format!("phosphor-groups-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = three_tracks();
        let plain = dir.join("plain.phos");
        assert!(app.do_save(&plain.display().to_string()));
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("\"groups\""));

        app.nav.track_cursor = 1;
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        app.nav.tracks[1].volume = 0.5;
        press(&mut app, KeyCode::Char('f'));
        let path = dir.join("grouped.phos");
        assert!(app.do_save(&path.display().to_string()));

        let mut back = self::app();
        back.do_load(&path.display().to_string());
        assert_eq!(groups(&back), vec![(1, 2)], "the group did not come back over the same tracks");
        let group = &back.nav.tracks[1];
        assert_eq!((group.volume, group.folded, group.name.as_str()), (0.5, true, "group 1"));
        let id = group.mixer_id;
        assert!(back.nav.tracks[2..4].iter().all(|t| t.group == id));

        back.do_load(&plain.display().to_string());
        assert!(groups(&back).is_empty(), "the old song's group stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Undo bringing back a track whose group was ungrouped and grouped
    /// again since: it joins the group it sits in, never a dead one.
    #[test]
    fn undo_never_leaves_a_track_in_a_dead_group() {
        let mut app = three_tracks();
        press_shift(&mut app, 'J');
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        // Delete the last track in it.
        app.nav.track_cursor = 3;
        app.nav.confirm_modal.show(crate::state::ConfirmKind::DeleteTrack, "x");
        press(&mut app, KeyCode::Char('y'));
        // Ungroup, then undo the ungroup (a new group) and the delete.
        app.nav.track_cursor = 0;
        press(&mut app, KeyCode::Char('G'));
        press(&mut app, KeyCode::Char('u'));
        press(&mut app, KeyCode::Char('u'));
        let live: Vec<Option<usize>> = app.nav.tracks.iter().filter(|t| t.is_group()).map(|t| t.mixer_id).collect();
        for track in app.nav.tracks.iter().filter(|t| t.group.is_some()) {
            assert!(live.contains(&track.group), "'{}' names a group that is gone", track.name);
        }
        assert_eq!(groups(&app), vec![(0, 3)], "the track did not come back into its group");
    }

    /// A section lifted, then two of its tracks grouped (a row added above
    /// them), then stamped: the music lands on the tracks it came from,
    /// never on the group's strip.
    #[test]
    fn a_section_pasted_after_grouping_lands_on_its_own_tracks() {
        use phosphor_core::clip::NoteSnapshot;
        let mut app = three_tracks();
        let bar = phosphor_core::transport::Transport::PPQ * 4;
        for (row, pitch) in [(0usize, 60u8), (1, 64), (2, 67)] {
            let note = NoteSnapshot { note: pitch, velocity: 100, start_tick: 0, duration_ticks: 240, muted: false };
            app.nav.tracks[row].clips.push(crate::state::Clip::of_notes(0, bar, vec![note]));
        }
        let ids: Vec<Option<usize>> = app.nav.tracks[..3].iter().map(|t| t.mixer_id).collect();
        app.nav.loop_editor.set_region(0, bar);
        app.yank_loop_section();
        // Group the second and third tracks: a group row goes in above them.
        app.nav.track_cursor = 1;
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(groups(&app).len(), 1);
        app.nav.loop_editor.set_region(4 * bar, 5 * bar);
        app.paste_loop_section(true, 1);
        let pitches_at = |id: Option<usize>| -> Vec<u8> {
            let track = app.nav.tracks.iter().find(|t| t.mixer_id == id).unwrap();
            track
                .clips
                .iter()
                .flat_map(|c| c.notes.iter().filter(move |n| c.start_tick + n.start_tick == 4 * bar).map(|n| n.note))
                .collect()
        };
        assert_eq!(pitches_at(ids[0]), vec![60]);
        assert_eq!(pitches_at(ids[1]), vec![64]);
        assert_eq!(pitches_at(ids[2]), vec![67]);
        assert!(app.nav.tracks.iter().filter(|t| t.is_group()).all(|t| t.clips.is_empty()), "music landed on the group");
    }

    /// A group holds no clips: drawing a note on it is refused in words,
    /// and so is arming it.
    #[test]
    fn a_group_takes_no_notes_and_no_arm() {
        let mut app = three_tracks();
        press_shift(&mut app, 'J');
        press(&mut app, KeyCode::Char('g'));
        let group = groups(&app)[0].0;
        app.nav.track_cursor = group;
        app.draw_note(0, 60);
        assert!(app.nav.tracks[group].clips.is_empty(), "a note made a clip on the group");
        assert_eq!(app.live_status().unwrap_or_default(), "a group holds no clips \u{00b7} its tracks play the music");
        app.nav.toggle_arm_at(group);
        assert!(!app.nav.tracks[group].armed);
    }
}
