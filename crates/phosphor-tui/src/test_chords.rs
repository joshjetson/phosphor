//! The chord track and chord follow, driven the way the front end drives
//! them: following set and refused, printed into a clip, heard in a render,
//! saved and opened.

#[cfg(test)]
pub(crate) mod tests {
    use phosphor_app::chords::{parse, ChordPoint, ChordTrack};
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::midi_fx::Follow;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::{Clip, InstrumentType, TrackElement};

    const BAR: i64 = Transport::PPQ * 4;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    pub(crate) fn app_with(instrument: InstrumentType) -> (App, usize) {
        let mut app = app();
        app.create_instrument_track(instrument);
        let ti = app.nav.track_cursor;
        (app, ti)
    }

    /// `names` a bar each from bar 1.
    pub(crate) fn chords(app: &mut App, names: &[&str]) {
        app.nav.chords = ChordTrack::new(
            names
                .iter()
                .enumerate()
                .map(|(i, name)| ChordPoint { tick: i as i64 * BAR, chord: parse(name).unwrap() })
                .collect(),
        );
        app.push_chord_map();
    }

    /// A clip of one-beat notes, one on the downbeat of each bar.
    pub(crate) fn clip_of(app: &mut App, ti: usize, notes: &[u8]) {
        let bars = notes.len() as i64;
        app.nav.tracks[ti].clips.push(Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: bars * BAR,
            notes: notes
                .iter()
                .enumerate()
                .map(|(i, &note)| NoteSnapshot::new(note, 100, i as i64 * BAR, Transport::PPQ))
                .collect(),
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        });
        app.nav.open_clip_view(ti, 0);
    }

    pub(crate) fn pitches(app: &App, ti: usize) -> Vec<u8> {
        app.nav.tracks[ti].clips[0].notes.iter().map(|n| n.note).collect()
    }

    /// Enter on the follow cell walks off → scale → chords → voicing → off,
    /// each step undoable, and the engine's switch moves with it.
    #[test]
    fn the_follow_cell_steps_and_undoes() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        app.nav.track_element = TrackElement::Follow;
        let engine = |app: &App| {
            Follow::from_u8(
                app.nav.tracks[ti].handle.as_ref().unwrap().config.follow.load(std::sync::atomic::Ordering::Relaxed),
            )
        };
        for want in [Follow::Scale, Follow::Chords, Follow::Voicing, Follow::Off] {
            app.cycle_follow();
            assert_eq!(app.nav.tracks[ti].follow, want);
            assert_eq!(engine(&app), want, "the audio thread was not told");
        }
        app.perform_undo();
        assert_eq!(app.nav.tracks[ti].follow, Follow::Voicing, "undo did not step back");
        assert_eq!(engine(&app), Follow::Voicing);
        app.perform_redo();
        assert_eq!(app.nav.tracks[ti].follow, Follow::Off);
    }

    /// A Drum Rack's keys are sounds, not pitches: following is refused in
    /// words, and even a mode that reached it some other way is never
    /// heard.
    #[test]
    fn drums_never_follow() {
        let (mut app, ti) = app_with(InstrumentType::DrumRack);
        app.cycle_follow();
        assert_eq!(app.nav.tracks[ti].follow, Follow::Off, "a Drum Rack took a follow mode");
        let said = app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
        assert!(said.contains("Drum Rack"), "the refusal did not say why: {said}");

        app.nav.tracks[ti].follow = Follow::Chords;
        app.nav.tracks[ti].sync_to_audio();
        assert_eq!(app.nav.tracks[ti].engine_follow(), Follow::Off);
        let heard = app.nav.tracks[ti].handle.as_ref().unwrap().config.follow.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(heard, 0, "the drums were told to follow");

        // A sampler's pads are a map too; its keys mode is an instrument.
        let (mut app, ti) = app_with(InstrumentType::Sampler);
        app.cycle_follow();
        assert_eq!(app.nav.tracks[ti].follow, Follow::Off, "a pad map took a follow mode");
    }

    /// `c` prints the followed notes into the clip — E under C stays E,
    /// under F it becomes F — switches following off so nothing bends
    /// twice, and one undo brings back both the played notes and the mode.
    #[test]
    fn a_print_writes_the_followed_notes_as_one_undo_step() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["C", "F", "Bbmaj7"]);
        clip_of(&mut app, ti, &[64, 64, 64]);
        app.nav.tracks[ti].follow = Follow::Chords;
        app.nav.tracks[ti].sync_to_audio();

        app.refresh_ghost_notes();
        let ghosts: Vec<u8> = app.nav.ghost_notes.iter().map(|n| n.note).collect();
        assert_eq!(ghosts, vec![64, 65, 65], "the ghosts are not the followed notes");

        app.commit_midi_fx();
        assert_eq!(pitches(&app, ti), vec![64, 65, 65], "the print is not the followed notes");
        assert_eq!(app.nav.tracks[ti].follow, Follow::Off, "following stayed on after the print");
        let starts: Vec<i64> = app.nav.tracks[ti].clips[0].notes.iter().map(|n| n.start_tick).collect();
        assert_eq!(starts, vec![0, BAR, 2 * BAR], "the print moved notes in time");

        app.perform_undo();
        assert_eq!(pitches(&app, ti), vec![64, 64, 64], "undo did not bring the played notes back");
        assert_eq!(app.nav.tracks[ti].follow, Follow::Chords, "undo did not bring following back");
    }

    // ── The ruler's chord row, by the keys ──

    use crate::test_support::{press, press_ctrl, screen, type_line};
    use crossterm::event::KeyCode;

    fn on_chord_row() -> App {
        let mut app = app();
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('t'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.ruler.row, crate::state::ruler::RulerRow::Chords);
        app
    }

    /// The ruler opens on the tempo row every time, whichever row it was
    /// closed on, so "spc+t, then j j" always reaches the chords.
    #[test]
    fn the_ruler_always_opens_on_the_tempo_row() {
        use crate::state::ruler::RulerRow;
        let mut app = on_chord_row();
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.ruler.open);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('t'));
        assert_eq!(app.nav.ruler.row, RulerRow::Tempo, "it reopened on the row it was left on");
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.nav.ruler.row, RulerRow::Chords);
    }

    fn add(app: &mut App, name: &str) {
        press(app, KeyCode::Char('a'));
        type_line(app, name);
        press(app, KeyCode::Enter);
    }

    fn names(app: &App) -> Vec<(i64, String)> {
        app.nav.chords.points().iter().map(|p| (p.tick, p.name())).collect()
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    /// Cm7 | F7 | Bbmaj7 typed on the chord row, a bad name refused in
    /// words, F7 held and stretched with L, put down, undone, deleted.
    #[test]
    fn a_chord_row_journey_types_stretches_deletes_and_undoes() {
        let mut app = on_chord_row();
        let _ = app.drain_mixer_commands();
        add(&mut app, "Cm7");
        press(&mut app, KeyCode::Char('l'));
        add(&mut app, "F7");
        press(&mut app, KeyCode::Char('l'));
        add(&mut app, "Bbmaj7");
        assert_eq!(names(&app), vec![(0, "Cm7".into()), (BAR, "F7".into()), (2 * BAR, "Bbmaj7".into())]);
        assert_eq!(status(&app), "Bbmaj7 at bar 3");
        let sent = app.drain_mixer_commands();
        assert!(
            sent.iter().any(|c| matches!(c, phosphor_core::mixer::MixerCommand::SetChordMap(m) if m.at(BAR).is_some())),
            "the engine never heard the chords"
        );
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("Cm7") && shown.contains("Bbmaj7"), "the chord row is not drawn:\n{shown}");
        assert!(shown.contains("chords"), "the row has no name:\n{shown}");

        add(&mut app, "Hx");
        assert_eq!(status(&app), "can't read 'Hx' \u{00b7} try Cm7 or F#maj9 \u{00b7} a to try again");
        assert_eq!(app.nav.chords.points().len(), 3, "a refused name changed the chords");

        // Hold F7 and give it two bars: Bbmaj7 moves to bar 4.
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.ruler.held);
        press(&mut app, KeyCode::Char('L'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(names(&app)[2], (3 * BAR, "Bbmaj7".into()));
        // One u takes the whole stretch back.
        app.perform_undo();
        assert_eq!(names(&app)[2], (2 * BAR, "Bbmaj7".into()));

        // d asks, by name; y deletes; u brings it back.
        press(&mut app, KeyCode::Char('d'));
        assert!(screen(&app, 120, 30).contains("Delete F7 at bar 2?"), "the question does not name the chord");
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.chords.points().len(), 2);
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(app.nav.chords.points().len(), 3);
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.chords.points().len(), 2);
    }

    /// `r` listens to the keyboard; Enter names what was played and puts it
    /// at the cursor.
    #[test]
    fn r_learns_a_chord_from_the_keyboard() {
        use phosphor_midi::message::MidiMessageType;
        let mut app = on_chord_row();
        // No keyboard: said, and no listening for one.
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(status(&app), "no MIDI keyboard connected \u{00b7} a types a chord");
        assert!(app.nav.ruler.learn.is_none(), "listened with nothing to listen to");
        app.midi_keyboard_stand_in = true;
        press(&mut app, KeyCode::Char('r'));
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("-- LISTEN --"), "{shown}");
        for note in [57, 60, 64, 67] {
            app.handle_tap_event(MidiMessageType::NoteOn { channel: 0, note, velocity: 90 }, None);
        }
        assert!(status(&app).starts_with("hearing Am7"), "{}", status(&app));
        for note in [57, 60, 64, 67] {
            app.handle_tap_event(MidiMessageType::NoteOff { channel: 0, note, velocity: 0 }, None);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(names(&app), vec![(0, "Am7".into())]);
        assert!(app.nav.ruler.learn.is_none());
        // Esc lets a learn go with nothing changed.
        press(&mut app, KeyCode::Char('r'));
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.ruler.learn.is_none());
        assert!(app.nav.ruler.open, "Esc out of a learn closed the ruler");
    }

    /// `P` picks a saved progression with j/k and Enter stamps it a bar a
    /// chord from the cursor — one undo step.
    #[test]
    fn p_stamps_a_saved_progression() {
        let mut app = on_chord_row();
        press(&mut app, KeyCode::Char('P'));
        assert!(status(&app).starts_with("progression 2-5-1 in C: Dm9 G13 Cmaj9"), "{}", status(&app));
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("-- PROG --"));
        // The bank as a list: every progression, the cursor on the first.
        assert!(shown.contains("pick a progression \u{00b7} key C"), "{shown}");
        assert!(shown.contains("\u{25B6} 2-5-1") && shown.contains("gospel v"), "{shown}");
        // In the smallest terminal it still draws, the cursor row in view.
        press(&mut app, KeyCode::Char('l'));
        for _ in 0..7 {
            press(&mut app, KeyCode::Char('j'));
        }
        let small = screen(&app, 60, 16);
        assert!(small.contains("key C#") || small.contains("key Db"), "{small}");
        assert!(small.contains("\u{25B6} quality"), "{small}");
        for _ in 0..7 {
            press(&mut app, KeyCode::Char('k'));
        }
        press(&mut app, KeyCode::Char('h'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(names(&app), vec![(0, "Dm9".into()), (BAR, "G13".into()), (2 * BAR, "Cmaj9".into())]);
        assert!(status(&app).starts_with("2-5-1 put in"), "{}", status(&app));
        app.perform_undo();
        assert!(app.nav.chords.is_empty(), "the stamp was not one undo step");
        // p with nothing copied points at P.
        press(&mut app, KeyCode::Char('p'));
        assert!(status(&app).contains("P puts in a progression"), "{}", status(&app));
    }

    /// y/p copy a chord along the row.
    #[test]
    fn chords_copy_and_paste_on_the_row() {
        let mut app = on_chord_row();
        add(&mut app, "Ebmaj9");
        press(&mut app, KeyCode::Char('y'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(names(&app), vec![(0, "Ebmaj9".into()), (2 * BAR, "Ebmaj9".into())]);
    }

    /// The loop brace's section copy carries the chords with the notes, and
    /// one undo takes both back.
    #[test]
    fn a_section_copy_carries_its_chords() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["Cm7", "F7"]);
        clip_of(&mut app, ti, &[60]);
        app.nav.loop_editor.set_region(0, BAR);
        app.yank_loop_section();
        app.nav.loop_editor.set_region(4 * BAR, 5 * BAR);
        app.paste_loop_section(true, 1);
        assert_eq!(app.nav.chords.chord_at(4 * BAR).unwrap().name(), "Cm7", "the chord did not travel");
        assert_eq!(app.nav.chords.chord_at(5 * BAR).unwrap().name(), "F7", "what followed the paste was lost");
        assert_eq!(app.nav.chord_map.at(4 * BAR).map(|c| c.root), Some(0), "the engine was not told");
        app.perform_undo();
        assert_eq!(app.nav.chords.chord_at(4 * BAR).unwrap().name(), "F7", "undo left the pasted chord");
    }

    /// The smallest terminal: three rows fold onto one line and nothing
    /// falls over; the top bar names the chord at the playhead.
    #[test]
    fn the_chord_row_draws_in_a_small_terminal() {
        let mut app = on_chord_row();
        add(&mut app, "Cm7");
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("Cm7"), "{shown}");
        for (w, h) in [(60, 16), (40, 10), (200, 60)] {
            let _ = screen(&app, w, h);
        }
    }

    /// The chords and every track's follow mode cross a save and an open
    /// unchanged, and reach the engine on the way in.
    #[test]
    fn the_chord_track_and_follow_survive_a_save() {
        let dir = std::env::temp_dir().join(format!("phosphor-chords-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("chords.phos");
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["Cm7", "F7", "Bbmaj7"]);
        app.nav.tracks[ti].follow = Follow::Voicing;
        assert!(app.do_save(&path.display().to_string()));

        let mut opened = self::app();
        opened.do_load(&path.display().to_string());
        assert_eq!(opened.nav.chords, app.nav.chords);
        let names: Vec<String> = opened.nav.chords.points().iter().map(ChordPoint::name).collect();
        assert_eq!(names, vec!["Cm7", "F7", "Bbmaj7"]);
        let track = opened.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Synth)).unwrap();
        assert_eq!(track.follow, Follow::Voicing);
        assert_eq!(opened.nav.chord_map.at(BAR).map(|c| c.root), Some(5), "the engine's map is not the song's");

        // And a song without chords opened over it takes them away.
        let empty = dir.join("empty.phos");
        let mut blank = self::app();
        assert!(blank.do_save(&empty.display().to_string()));
        opened.do_load(&empty.display().to_string());
        assert!(opened.nav.chords.is_empty());
        assert!(opened.nav.chord_map.nothing_to_follow(), "the old song's chords stayed in the engine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A group has no notes of its own to bend.
    #[test]
    fn a_group_refuses_to_follow() {
        let group = crate::state::TrackState::new("group 1", 0, false, phosphor_core::project::TrackKind::Group, vec![]);
        assert_eq!(group.follow_refusal(), Some("a group has no notes \u{00b7} follow its tracks"));
    }

    /// Pads or keys decides whether a sampler may follow, and the engine
    /// hears the answer at once — and again on undo.
    #[test]
    fn a_sampler_switched_to_pads_stops_following() {
        let (mut app, ti) = app_with(InstrumentType::Sampler);
        let heard = |app: &App| {
            Follow::from_u8(app.nav.tracks[ti].handle.as_ref().unwrap().config.follow.load(std::sync::atomic::Ordering::Relaxed))
        };
        app.toggle_sampler_map_mode();
        app.write_follow(ti, Follow::Chords);
        assert_eq!(heard(&app), Follow::Chords, "a sampler in keys mode did not follow");
        app.toggle_sampler_map_mode();
        assert_eq!(heard(&app), Follow::Off, "pads were still being bent onto chords");
        app.perform_undo();
        assert_eq!(heard(&app), Follow::Chords, "undo back to keys did not follow again");
    }

    /// A freeze made out of date by a chord change stays out of date after
    /// a save and an open: the chords it heard cross the file with it.
    #[test]
    fn a_stale_freeze_stays_stale_across_a_save() {
        use phosphor_app::freeze::{Followed, Frozen};
        let dir = std::env::temp_dir().join(format!("phosphor-chords-freeze-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stale.phos");
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["Cm7"]);
        app.nav.tracks[ti].follow = Follow::Chords;
        let heard = ChordTrack::new(vec![ChordPoint { tick: 0, chord: parse("F7").unwrap() }]);
        app.nav.tracks[ti].frozen = Some(Frozen::new(
            std::path::PathBuf::from("stale.samples/freeze/synth.wav"),
            None,
            std::sync::Arc::clone(&app.nav.tempo),
            Some(Followed::of(heard.clone())),
        ));
        assert!(app.do_save(&path.display().to_string()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("frozen_chords"), "the chords it heard were not saved");

        let mut opened = self::app();
        opened.do_load(&path.display().to_string());
        let track = opened.nav.tracks.iter().find(|t| t.instrument_type == Some(InstrumentType::Synth)).unwrap();
        let frozen = track.frozen.as_ref().expect("the freeze was lost");
        assert_eq!(frozen.chords.as_ref().map(|f| &f.names), Some(&heard));
        assert!(!frozen.chorded_by(&opened.nav.chord_map), "the freeze came back in date");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A merge paste of a stretch with chords replaces the chords there:
    /// two harmonies cannot sound at once.
    #[test]
    fn a_merged_section_paste_still_replaces_its_chords() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["Cm7", "F7", "Bbmaj7", "Ebmaj7"]);
        clip_of(&mut app, ti, &[60]);
        app.nav.loop_editor.set_region(0, BAR);
        app.yank_loop_section();
        app.nav.loop_editor.set_region(2 * BAR, 3 * BAR);
        app.paste_loop_section(false, 1);
        assert_eq!(app.nav.chords.chord_at(2 * BAR).unwrap().name(), "Cm7");
        assert_eq!(app.nav.chords.chord_at(3 * BAR).unwrap().name(), "Ebmaj7");
    }

    /// Printing one clip turns the track's follow off, which reaches every
    /// other clip on it too — and the line says so.
    #[test]
    fn a_print_says_what_else_it_changed() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        chords(&mut app, &["C", "F"]);
        clip_of(&mut app, ti, &[64, 64]);
        let mut other = app.nav.tracks[ti].clips[0].clone();
        other.start_tick = 4 * BAR;
        app.nav.tracks[ti].clips.push(other);
        app.nav.tracks[ti].follow = Follow::Chords;
        app.nav.tracks[ti].sync_to_audio();
        app.nav.open_clip_view(ti, 0);
        app.commit_midi_fx();
        let said = status(&app);
        assert!(said.ends_with("1 other clip too"), "{said}");
        assert!(said.chars().count() <= 60, "{said}");
    }
}

