//! Linked clips through the keys: `D` and `Y` make them, an edit to one is
//! made to all in one undo step, the refusals say where, `c` unlinks, and
//! the song file keeps them.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift, screen};

    const BEAT: i64 = Transport::PPQ;
    const BAR: i64 = 4 * BEAT;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn said(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    fn synth_track(app: &mut App) -> usize {
        app.nav.instrument_modal.cursor = 0;
        let instrument = app.nav.instrument_modal.selected_instrument().unwrap();
        app.create_instrument_track(instrument);
        app.nav.track_cursor
    }

    /// Hold clip `clip` of track `track`, as `Enter` on it does.
    fn hold(app: &mut App, track: usize, clip: usize) {
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_cursor = track;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(clip);
        app.nav.element_locked = true;
        app.nav.sync_clip_view_target();
    }

    /// Two synth tracks; the first holds a two-bar clip at bar 1, held.
    fn two_tracks() -> (App, usize, usize) {
        let mut app = app();
        let a = synth_track(&mut app);
        let b = synth_track(&mut app);
        let notes = vec![NoteSnapshot::new(60, 100, 0, BEAT), NoteSnapshot::new(64, 100, BAR, BEAT)];
        app.place_clip(a, Clip::of_notes(0, 2 * BAR, notes));
        hold(&mut app, a, 0);
        (app, a, b)
    }

    /// `Y` on the held clip, then `P` on track `to`: a linked copy on the
    /// same bars there.
    fn link_across(app: &mut App, from: usize, to: usize) {
        hold(app, from, 0);
        press_shift(app, 'Y');
        assert_eq!(said(app), "linked copy of clip 1 \u{b7} p or P lays it down");
        hold(app, to, 0);
        app.nav.element_locked = false;
        app.nav.track_element = TrackElement::Label;
        press_shift(app, 'P');
    }

    fn undo_all(app: &mut App) {
        for _ in 0..30 {
            app.perform_undo();
        }
    }

    #[test]
    fn d_lays_a_linked_copy_after_the_clip_and_says_so() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'D');
        assert_eq!(said(&app), "clip 2 linked to clip 1 \u{b7} edits show in both");
        let clips = &app.nav.tracks[a].clips;
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[1].start_tick, 2 * BAR);
        assert!(clips[0].link.is_some() && clips[0].link == clips[1].link);
        assert!(clips[0].same_content(&clips[1]));
        // Both are marked on the timeline in place of their numbers.
        let shown = screen(&app, 120, 32);
        assert_eq!(shown.matches('\u{2261}').count(), 2, "{shown}");
        // One undo takes the copy and the link away.
        app.perform_undo();
        assert_eq!(app.nav.tracks[a].clips.len(), 1);
        assert_eq!(app.nav.tracks[a].clips[0].link, None);
    }

    #[test]
    fn plain_y_p_and_d_stay_copies_of_their_own() {
        let (mut app, a, _) = two_tracks();
        press(&mut app, KeyCode::Char('d'));
        press(&mut app, KeyCode::Char('y'));
        press(&mut app, KeyCode::Char('p'));
        assert!(app.nav.tracks[a].clips.iter().all(|c| c.link.is_none()));
    }

    /// The decided journey: a copy on another track, a note drawn in one,
    /// heard in both; one `u` takes it out of both, `Ctrl+R` puts it back.
    #[test]
    fn an_edit_in_one_copy_shows_in_every_copy_and_undoes_in_one_step() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        let name = app.nav.tracks[a].name.clone();
        assert_eq!(said(&app), format!("clip 1 linked to {name} \u{b7} edits show in both"));
        assert_eq!(app.nav.tracks[b].clips[0].start_tick, 0);
        let _ = app.drain_mixer_commands();

        app.nav.target_clip(b, 0);
        app.draw_note(3, 72);
        app.send_clip_update();
        let (left, right) = (&app.nav.tracks[a].clips[0], &app.nav.tracks[b].clips[0]);
        assert!(right.notes.iter().any(|n| n.note == 72));
        assert!(left.same_content(right), "the copy on the other track missed the edit");
        // The engine was told both.
        let sent = app.drain_mixer_commands();
        let told = |track: usize| {
            let id = app.nav.tracks[track].mixer_id;
            sent.iter().rev().find_map(|c| match c {
                phosphor_core::mixer::MixerCommand::UpdateClip { track_id, events, .. } if Some(*track_id) == id => Some(events.clone()),
                _ => None,
            })
        };
        assert_eq!(told(a).unwrap(), app.nav.tracks[a].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));
        assert_eq!(told(b).unwrap(), app.nav.tracks[b].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));

        app.perform_undo();
        assert!(!app.nav.tracks[a].clips[0].notes.iter().any(|n| n.note == 72));
        assert!(!app.nav.tracks[b].clips[0].notes.iter().any(|n| n.note == 72));
        app.perform_redo();
        assert!(app.nav.tracks[a].clips[0].notes.iter().any(|n| n.note == 72));
        assert!(app.nav.tracks[b].clips[0].notes.iter().any(|n| n.note == 72));
    }

    #[test]
    fn deleting_a_note_in_edit_mode_deletes_it_in_every_copy() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'D');
        app.nav.target_clip(a, 1);
        app.enter_edit_mode();
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.nav.tracks[a].clips[1].notes.len(), 1);
        assert_eq!(app.nav.tracks[a].clips[0].notes.len(), 1);
    }

    #[test]
    fn a_stretch_stretches_every_copy_or_none_naming_where() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        hold(&mut app, a, 0);
        press_shift(&mut app, 'L');
        assert_eq!(app.nav.tracks[b].clips[0].length_ticks, 2 * BAR + BEAT);
        // Something on the other track just past the copy: the next
        // stretch would run into it, so nothing changes, in words.
        app.place_clip(b, Clip::of_notes(2 * BAR + BEAT, BAR, Vec::new()));
        hold(&mut app, a, 0);
        let name = app.nav.tracks[b].name.clone();
        press_shift(&mut app, 'L');
        assert_eq!(said(&app), format!("clip 2 on {name} in the way \u{b7} can't stretch"));
        assert_eq!(app.nav.tracks[a].clips[0].length_ticks, 2 * BAR + BEAT);
        // Shrinking always has room; one undo puts both back — the run of
        // H on the held clip is one step.
        press_shift(&mut app, 'H');
        press_shift(&mut app, 'H');
        assert_eq!(app.nav.tracks[b].clips[0].length_ticks, 2 * BAR - BEAT);
        app.perform_undo();
        assert_eq!(app.nav.tracks[a].clips[0].length_ticks, 2 * BAR + BEAT);
        assert_eq!(app.nav.tracks[b].clips[0].length_ticks, 2 * BAR + BEAT);
    }

    #[test]
    fn a_trim_moves_every_copys_front_with_its_music() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'D');
        hold(&mut app, a, 0);
        press_ctrl(&mut app, 'l');
        let clips = &app.nav.tracks[a].clips;
        assert_eq!((clips[0].start_tick, clips[1].start_tick), (BEAT, 2 * BAR + BEAT));
        assert!(clips[0].same_content(&clips[1]));
        assert_eq!(clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), clips[1].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));
    }

    #[test]
    fn o_loops_every_copy() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        hold(&mut app, b, 0);
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(app.nav.tracks[a].clips[0].loop_ticks, Some(2 * BAR));
        app.perform_undo();
        assert_eq!(app.nav.tracks[a].clips[0].loop_ticks, None);
        assert_eq!(app.nav.tracks[b].clips[0].loop_ticks, None);
    }

    #[test]
    fn c_unlinks_a_copy_and_a_group_of_one_is_its_own() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'D');
        hold(&mut app, a, 1);
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(said(&app), "clip 2 is its own now \u{b7} its edits stay here");
        // The one left is a clip of its own: c says so, and nothing is
        // marked linked.
        hold(&mut app, a, 0);
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(said(&app), "clip 1 isn't linked \u{b7} Y yanks a linked copy");
        assert!(!screen(&app, 120, 32).contains('\u{2261}'));
        // Edits stay where they are made.
        app.nav.target_clip(a, 1);
        app.draw_note(5, 79);
        assert!(!app.nav.tracks[a].clips[0].notes.iter().any(|n| n.note == 79));
        undo_all(&mut app);
        assert_eq!(app.nav.tracks[a].clips.len(), 1);
    }

    #[test]
    fn audio_clips_refuse_to_link() {
        let mut app = app();
        app.create_audio_track();
        let ti = app.nav.track_cursor;
        let take = AudioTake { path: std::path::PathBuf::from("voice.wav"), pcm: None, skip: 0 };
        app.place_clip(ti, Clip::of_audio(0, BAR, AudioClip::of_take(take)));
        hold(&mut app, ti, 0);
        press_shift(&mut app, 'D');
        assert_eq!(said(&app), "audio clips can't link yet \u{b7} y copies it");
        press_shift(&mut app, 'Y');
        assert_eq!(app.nav.tracks[ti].clips.len(), 1);
        assert!(app.yanked_link.is_none());
    }

    fn freeze(app: &mut App, track: usize) {
        let map = std::sync::Arc::clone(&app.nav.tempo);
        app.nav.tracks[track].frozen =
            Some(phosphor_app::freeze::Frozen { path: "f.wav".into(), pcm: None, map, chords: None, sounds_until: 0.0, keys: None, keys_changed: false });
    }

    #[test]
    fn a_copy_on_a_frozen_track_refuses_edits_naming_it() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        freeze(&mut app, b);
        let name = app.nav.tracks[b].name.clone();
        let words = format!("'{name}' is frozen \u{b7} F on it unfreezes it");
        hold(&mut app, a, 0);
        press_shift(&mut app, 'L');
        assert_eq!(said(&app), words);
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(said(&app), words);
        // And in the piano roll.
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.target_clip(a, 0);
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(said(&app), words);
        assert!(app.nav.tracks[a].clips[0].same_content(&app.nav.tracks[b].clips[0]));
        assert_eq!(app.nav.tracks[a].clips[0].length_ticks, 2 * BAR);
    }

    #[test]
    fn deleting_one_copy_deletes_only_it() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        hold(&mut app, b, 0);
        app.nav.element_locked = false;
        app.execute_delete(ConfirmKind::DeleteClip);
        assert!(app.nav.tracks[b].clips.is_empty());
        assert_eq!(app.nav.tracks[a].clips.len(), 1);
        assert!(app.nav.link_copies(a, 0).is_empty());
    }

    #[test]
    fn duplicating_a_track_gives_it_clips_of_its_own() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'D');
        hold(&mut app, a, 0);
        app.nav.element_locked = false;
        app.duplicate_current_track();
        assert!(app.nav.tracks[a + 1].clips.iter().all(|c| c.link.is_none()));
        assert_eq!(app.nav.link_copies(a, 0).len(), 1, "the original pair stays linked");
    }

    #[test]
    fn a_print_unlinks_the_tracks_copies_and_says_so() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        app.add_midi_fx(a, MidiFxType::Arp);
        app.nav.target_clip(a, 0);
        app.commit_midi_fx();
        assert!(said(&app).starts_with("printed, unlinked \u{b7} "), "{}", said(&app));
        assert!(said(&app).chars().count() <= 44, "{}", said(&app));
        assert_eq!(app.nav.tracks[a].clips[0].link, None);
        assert!(app.nav.link_copies(b, 0).is_empty());
        app.perform_undo();
        assert_eq!(app.nav.link_copies(b, 0), vec![(a, 0)]);
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-clip-link-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    #[test]
    fn links_round_trip_and_a_song_without_them_writes_nothing_new() {
        let (mut app, a, b) = two_tracks();
        let plain = scratch("plain");
        assert!(app.do_save(plain.to_str().unwrap()));
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("\"link\""));

        link_across(&mut app, a, b);
        let linked = scratch("linked");
        assert!(app.do_save(linked.to_str().unwrap()));
        let mut opened = self::app();
        opened.do_load(linked.to_str().unwrap());
        let rows: Vec<usize> = (0..opened.nav.tracks.len()).filter(|&t| !opened.nav.tracks[t].clips.is_empty()).collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(opened.nav.link_copies(rows[0], 0), vec![(rows[1], 0)]);
        // An edit in the reopened song still lands in both.
        opened.nav.target_clip(rows[1], 0);
        opened.draw_note(2, 70);
        assert!(opened.nav.tracks[rows[0]].clips[0].notes.iter().any(|n| n.note == 70));
    }

    #[test]
    fn a_hand_edited_copy_that_differs_opens_as_its_own() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        let path = scratch("edited");
        assert!(app.do_save(path.to_str().unwrap()));
        let text = std::fs::read_to_string(&path).unwrap();
        let mut file: phosphor_app::session::SessionFile = serde_json::from_str(&text).unwrap();
        let edited = file.tracks.iter_mut().filter(|t| !t.clips.is_empty()).nth(1).unwrap();
        edited.clips[0].notes[0].velocity = 50;
        std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let mut opened = self::app();
        opened.do_load(path.to_str().unwrap());
        assert!(opened.nav.tracks.iter().flat_map(|t| &t.clips).all(|c| c.link.is_none()));
    }

    /// A Y yank does not outlive its song: after a new one opens, p lays a
    /// plain copy.
    #[test]
    fn a_linked_yank_does_not_cross_into_the_next_song() {
        let (mut app, a, _) = two_tracks();
        press_shift(&mut app, 'Y');
        assert!(app.yanked_link.is_some());
        app.clear_song(phosphor_core::tempo_map::TempoMap::constant(12_000));
        assert!(app.yanked_link.is_none());
        let _ = a;
    }

    /// Undoing an edit to linked copies rebuilds the tracks holding them
    /// on the audio thread, and leaves every other track playing.
    #[test]
    fn undoing_a_linked_edit_rebuilds_only_the_tracks_it_changed() {
        let (mut app, a, b) = two_tracks();
        let c = synth_track(&mut app);
        app.place_clip(c, Clip::of_notes(0, BAR, Vec::new()));
        link_across(&mut app, a, b);
        app.nav.target_clip(b, 0);
        app.draw_note(3, 72);
        let _ = app.drain_mixer_commands();
        app.perform_undo();
        let sent = app.drain_mixer_commands();
        let rebuilt = |track: usize| {
            let id = app.nav.tracks[track].mixer_id;
            sent.iter().any(|m| matches!(m, phosphor_core::mixer::MixerCommand::RemoveClip { track_id, .. } if Some(*track_id) == id))
        };
        assert!(rebuilt(a) && rebuilt(b));
        assert!(!rebuilt(c), "a track the edit never touched was rebuilt");
    }

    /// The held copy's group is drawn on the smallest screen without
    /// trouble.
    #[test]
    fn linked_copies_draw_at_the_smallest_size() {
        let (mut app, a, b) = two_tracks();
        link_across(&mut app, a, b);
        hold(&mut app, a, 0);
        let shown = screen(&app, 60, 16);
        assert!(shown.contains('\u{2261}'), "{shown}");
        // With room, the number stays in front of the group's letters.
        assert!(screen(&app, 120, 32).contains("1\u{2261}"));
    }
}
