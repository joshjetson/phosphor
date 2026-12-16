//! The song key, driven the way the front end drives it: set from the
//! transport's key cell as one undo step, heard by scale follow wherever
//! no chord is, saved and opened, and folded to in the piano roll.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::chords::{ChordTrack, SongKey};
    use phosphor_core::chord_vocab::scale_mask;
    use phosphor_core::midi_fx::Follow;

    use crate::app::App;
    use crate::state::{ClipTab, ClipViewFocus, InstrumentType, Pane, TransportElement};
    use crate::test_chords::tests::{app_with, chords, clip_of, pitches};
    use crate::test_support::{press, press_ctrl, screen};

    fn status(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    const BAR: i64 = phosphor_core::transport::Transport::PPQ * 4;

    /// D dorian: the tonic two semitones up, the third scale in the list.
    const D_DORIAN: SongKey = SongKey { tonic: 2, scale: 2 };

    fn set_key(app: &mut App, key: Option<SongKey>) {
        app.nav.chords = app.nav.chords.clone().keyed(key);
        app.push_chord_map();
    }

    fn top_line(app: &App, width: u16, height: u16) -> String {
        screen(app, width, height).lines().next().unwrap_or("").to_string()
    }

    /// From the BPM cell, `l` reaches the key cell; Enter on an off key
    /// starts at C major with no chords; h/l move the tonic and j/k the
    /// scale, `off` at the top; Enter lets go — and the whole locked
    /// session is one undo step, redone whole.
    #[test]
    fn the_key_cell_sets_a_key_as_one_undo_step() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = TransportElement::Bpm;
        assert!(top_line(&app, 120, 32).contains("key:off"), "{}", top_line(&app, 120, 32));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.transport_ui.element, TransportElement::Key);

        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.chords.key(), Some(SongKey::C_MAJOR));
        assert!(app.nav.transport_ui.editing, "Enter did not lock the cell");
        assert!(status(&app).contains("key C major"), "{}", status(&app));
        assert!(screen(&app, 120, 32).contains("-- KEY --"), "no mode tag");

        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.chords.key(), Some(D_DORIAN));
        assert_eq!(status(&app), "key D dorian \u{00b7} fol scale snaps to it");
        assert_eq!(app.nav.chord_map.scale_at(0), scale_mask(0, phosphor_core::chord_vocab::scales::IONIAN), "the engine was not told");
        assert!(top_line(&app, 120, 32).contains("D dorian"), "{}", top_line(&app, 120, 32));

        // Up past major is off; back down finds the same tonic.
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('k'));
        }
        assert_eq!(app.nav.chords.key(), None);
        assert_eq!(status(&app), "key off \u{00b7} scale follow uses chords only");
        press(&mut app, KeyCode::Char('h'));
        assert!(status(&app).contains("j picks a scale"), "{}", status(&app));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 2, scale: 0 }));
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.transport_ui.editing);

        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.chords.key(), None, "one u did not undo the whole lock");
        assert!(app.nav.chord_map.nothing_to_follow(), "the engine kept the key");
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 2, scale: 0 }));
    }

    fn lock_key_cell(app: &mut App) {
        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = TransportElement::Key;
        press(app, KeyCode::Enter);
    }

    /// A `u` inside the lock puts the key back, and j/k then step from the
    /// key it put back, not the tonic the undone turn left behind.
    #[test]
    fn an_undo_inside_the_lock_steps_from_the_key_it_restored() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        let e_minor = SongKey { tonic: 4, scale: 1 };
        set_key(&mut app, Some(e_minor));
        lock_key_cell(&mut app);
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 5, scale: 1 }));
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.chords.key(), Some(e_minor));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.chords.key(), Some(SongKey { tonic: 4, scale: 2 }), "j stepped from the undone tonic");
    }

    /// A key turned in the lock, then a chord carried on the ruler: two
    /// steps, each undone on its own — the carry never swallows the key.
    #[test]
    fn a_ruler_hold_after_a_key_change_is_its_own_step() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        chords(&mut app, &["C"]);
        set_key(&mut app, Some(SongKey::C_MAJOR));
        lock_key_cell(&mut app);
        press(&mut app, KeyCode::Char('l'));
        let turned = app.nav.chords.key();
        app.toggle_ruler();
        assert!(!app.nav.transport_ui.editing, "opening the ruler left the key cell locked");
        for key in [KeyCode::Char('j'), KeyCode::Char('j'), KeyCode::Enter, KeyCode::Char('l'), KeyCode::Enter] {
            press(&mut app, key);
        }
        assert_eq!(app.nav.chords.points()[0].tick, BAR, "the chord was not carried");
        app.perform_undo();
        assert_eq!(app.nav.chords.points()[0].tick, 0, "the carry did not undo");
        assert_eq!(app.nav.chords.key(), turned, "the carry's undo took the key with it");
        app.perform_undo();
        assert_eq!(app.nav.chords.key(), Some(SongKey::C_MAJOR), "the key change was lost from the history");
    }

    /// A key change leaves a frozen track that follows chord tones in date;
    /// one that follows the scale goes out of date.
    #[test]
    fn only_a_track_that_hears_the_key_goes_stale_when_it_changes() {
        use phosphor_app::freeze::{Followed, Frozen};
        let (mut app, _) = app_with(InstrumentType::Synth);
        chords(&mut app, &["C"]);
        let frozen = |app: &App, hears_key: bool| {
            Frozen::new(
                std::path::PathBuf::from("x.wav"),
                None,
                std::sync::Arc::clone(&app.nav.tempo),
                Some(Followed::of(app.nav.chords.clone()).hearing_key(hears_key)),
            )
        };
        let (tones, scale) = (frozen(&app, false), frozen(&app, true));
        set_key(&mut app, Some(D_DORIAN));
        assert!(tones.chorded_by(&app.nav.chord_map), "a key change made a chord-tone freeze stale");
        assert!(!scale.chorded_by(&app.nav.chord_map), "a scale freeze stayed in date under a new key");
    }

    /// An off key's first Enter starts from the chord track's first chord.
    #[test]
    fn the_first_enter_starts_from_the_first_chord() {
        let (mut app, _) = app_with(InstrumentType::Synth);
        chords(&mut app, &["Dm7", "G7"]);
        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = TransportElement::Key;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.chords.key(), Some(D_DORIAN));
        // Leaving the pane lets go of the lock, and its step is kept.
        app.nav.focus_pane(Pane::Tracks);
        app.enforce_key_lock();
        assert!(!app.nav.transport_ui.editing);
        app.perform_undo();
        assert_eq!(app.nav.chords.key(), None);
        assert_eq!(app.nav.chords.points().len(), 2, "the chords went with the key");
    }

    /// With no chords at all, scale follow over a key snaps C# to C — in
    /// the ghosts and in a print — and a chord edit afterwards keeps the
    /// key.
    #[test]
    fn scale_follow_snaps_to_the_key_with_no_chords() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        set_key(&mut app, Some(SongKey::C_MAJOR));
        clip_of(&mut app, ti, &[61, 64]);
        app.nav.track_element = crate::state::TrackElement::Follow;
        app.cycle_follow();
        assert_eq!(app.nav.tracks[ti].follow, Follow::Scale);
        assert_eq!(status(&app), "follows C major \u{00b7} enter: chords");
        app.refresh_ghost_notes();
        let ghosts: Vec<u8> = app.nav.ghost_notes.iter().map(|n| n.note).collect();
        assert_eq!(ghosts, vec![60, 64], "the ghosts are not the snapped notes");
        app.commit_midi_fx();
        assert_eq!(pitches(&app, ti), vec![60, 64], "the print is not the snapped notes");

        chords(&mut app, &["F"]);
        assert_eq!(app.nav.chords.key(), None, "the helper replaces the track; set the key again");
        set_key(&mut app, Some(SongKey::C_MAJOR));
        let track = phosphor_app::state::ruler::set_chord(&app.nav.chords, 0, None);
        assert_eq!(track.key(), Some(SongKey::C_MAJOR), "a chord edit lost the key");
    }

    /// The key crosses a save and an open, and reaches the engine; a song
    /// without one writes no key at all; a freeze rendered through a key
    /// since taken away stays out of date across the file.
    #[test]
    fn the_key_survives_a_save_and_a_song_without_one_writes_nothing() {
        use phosphor_app::freeze::{Followed, Frozen};
        let dir = std::env::temp_dir().join(format!("phosphor-song-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("key.phos");
        let (mut app, ti) = app_with(InstrumentType::Synth);
        let plain = dir.join("plain.phos");
        assert!(app.do_save(&plain.display().to_string()));
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("\"key\""), "a song without a key wrote one");

        set_key(&mut app, Some(D_DORIAN));
        app.nav.tracks[ti].follow = Follow::Scale;
        assert!(app.do_save(&path.display().to_string()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"dorian\""), "the scale is not saved by name");
        let mut opened = crate::test_chords::tests::app_with(InstrumentType::Synth).0;
        opened.do_load(&path.display().to_string());
        assert_eq!(opened.nav.chords.key(), Some(D_DORIAN));
        assert_eq!(opened.nav.chord_map, app.nav.chord_map, "the engine's map is not the song's");

        // Opening a song without a key takes the old one away.
        opened.do_load(&plain.display().to_string());
        assert_eq!(opened.nav.chords.key(), None);
        assert!(opened.nav.chord_map.nothing_to_follow(), "the old key stayed in the engine");

        // Frozen through D dorian, the key since removed: stale, and stale
        // again after the file.
        let heard = ChordTrack::default().keyed(Some(D_DORIAN));
        app.nav.tracks[ti].frozen = Some(Frozen::new(
            std::path::PathBuf::from("key.samples/freeze/synth.wav"),
            None,
            std::sync::Arc::clone(&app.nav.tempo),
            Some(Followed::of(heard.clone())),
        ));
        set_key(&mut app, None);
        assert!(app.do_save(&path.display().to_string()));
        assert!(std::fs::read_to_string(&path).unwrap().contains("frozen_key"), "the key it heard was not saved");
        opened.do_load(&path.display().to_string());
        let track = opened.nav.tracks.iter().find(|t| t.frozen.is_some()).expect("the freeze was lost");
        let frozen = track.frozen.as_ref().unwrap();
        assert_eq!(frozen.chords.as_ref().map(|f| &f.names), Some(&heard));
        assert!(!frozen.chorded_by(&opened.nav.chord_map), "the freeze came back in date");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn on_piano_roll(app: &mut App) {
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
    }

    /// `f` folds the rows to the key — a row outside it that holds a note
    /// stays — j/k step by degree, `n` draws on a scale row, and `f`
    /// unfolds. With no key it says how to set one.
    #[test]
    fn f_folds_the_rows_to_the_key() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        clip_of(&mut app, ti, &[61, 64]);
        on_piano_roll(&mut app);
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(status(&app), "no key yet \u{00b7} Space+1, then key, sets one");
        assert!(!app.nav.clip_view.piano_roll.folded);

        set_key(&mut app, Some(SongKey::C_MAJOR));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(status(&app), "rows fold to C major \u{00b7} f unfolds");
        let roll = &app.nav.clip_view.piano_roll;
        assert!(roll.shows(61), "the out-of-key row holding a note was hidden");
        assert!(!roll.shows(63), "D# is not in C major and holds nothing");
        assert!(roll.shows(62) && roll.shows(65));

        app.nav.clip_view.piano_roll.cursor_to_note(64);
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.nav.clip_view.piano_roll.cursor_note, 65, "E up is F");
        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.nav.clip_view.piano_roll.cursor_note, 67, "F up is G, by degree");
        let before = app.nav.tracks[ti].clips[0].notes.len();
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.tracks[ti].clips[0].notes.len(), before + 1, "n did not draw on the scale row");

        for size in [(120, 32), (60, 16)] {
            let text = screen(&app, size.0, size.1);
            assert!(!text.contains("D#4"), "a folded roll drew a row outside the key at {size:?}");
        }
        press(&mut app, KeyCode::Char('f'));
        assert!(!app.nav.clip_view.piano_roll.folded);
        assert!(app.nav.clip_view.piano_roll.shows(63), "f did not unfold");
        assert!(screen(&app, 120, 32).contains("D#4"), "the unfolded roll does not show D#");
    }

    /// Drums never fold: their rows are sounds.
    #[test]
    fn drum_rows_refuse_to_fold() {
        let (mut app, ti) = app_with(InstrumentType::DrumRack);
        set_key(&mut app, Some(SongKey::C_MAJOR));
        clip_of(&mut app, ti, &[36, 38]);
        on_piano_roll(&mut app);
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(status(&app), "drum rows are sounds \u{00b7} they don't fold");
        assert!(!app.nav.clip_view.piano_roll.folded);
        assert!(app.nav.clip_view.piano_roll.shows(37));
    }
}
