//! Pattern clips through the keys: `"` opens the field, Enter plays what
//! reads and refuses what does not, a new pattern lands on the next bar
//! while the song plays, `c` prints, every change undoes, and the song file
//! and the export keep them.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_dsp::drum_rack::DrumRole;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};

    const BAR: i64 = 4 * Transport::PPQ;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn said(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// A track of `instrument`, its label cell selected on the tracks pane.
    fn track(app: &mut App, instrument: InstrumentType) -> usize {
        app.create_instrument_track(instrument);
        let t = app.nav.track_cursor;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.element_locked = false;
        app.nav.track_element = TrackElement::Label;
        t
    }

    fn kit_note(app: &App, t: usize, role: DrumRole) -> u8 {
        app.nav.tracks[t].drum_kit().and_then(|k| k.role_note(role)).unwrap_or(role.gm_note())
    }

    /// `"`, the text, Enter.
    fn type_pattern(app: &mut App, text: &str) {
        press(app, KeyCode::Char('"'));
        assert!(app.nav.input_modal.open, "the field opened");
        type_line(app, text);
        press(app, KeyCode::Enter);
    }

    fn notes(app: &App, t: usize, c: usize) -> Vec<(i64, u8)> {
        app.nav.tracks[t].clips[c].notes.iter().map(|n| (n.start_tick, n.note)).collect()
    }

    #[test]
    fn a_pattern_typed_on_a_drum_track_is_a_looping_clip_of_the_kits_notes() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        press(&mut app, KeyCode::Char('"'));
        assert!(screen(&app, 120, 32).contains("-- PATTERN --"));
        type_line(&mut app, "bd*2 [~ sn]");
        let shown = screen(&app, 120, 32);
        assert!(shown.contains("3 notes a bar"), "the field says how it plays: {shown}");
        press(&mut app, KeyCode::Enter);
        assert!(!app.nav.input_modal.open);
        let clip = &app.nav.tracks[t].clips[0];
        assert_eq!((clip.start_tick, clip.length_ticks, clip.loop_ticks), (0, 4 * BAR, Some(BAR)));
        assert_eq!(clip.pattern_text(), Some("bd*2 [~ sn]"));
        let (bd, sn) = (kit_note(&app, t, DrumRole::Kick), kit_note(&app, t, DrumRole::Snare));
        assert_eq!(notes(&app, t, 0), [(0, bd), (BAR / 4, bd), (3 * BAR / 4, sn)]);
        assert_eq!(said(&app), "pattern plays bars 1-4 \u{b7} Enter, then Shift+L stretches it");
        // The lanes show it is a pattern, and the engine plays it.
        assert!(screen(&app, 120, 32).contains("1 \"bd*2 [~ sn]"));
        // One undo takes the clip away; redo brings it back.
        app.perform_undo();
        assert!(app.nav.tracks[t].clips.is_empty());
        press_ctrl(&mut app, 'r');
        assert!(app.nav.tracks[t].clips[0].is_pattern());
    }

    #[test]
    fn a_pattern_that_does_not_read_keeps_the_field_and_changes_nothing() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd sn ]");
        assert!(app.nav.input_modal.open, "the field stays open");
        assert_eq!(said(&app), "`]` without `[` at col 7");
        assert!(screen(&app, 120, 32).contains("`]` without `[` at col 7"));
        assert!(app.nav.tracks[t].clips.is_empty());
        // Fixed, it plays; Esc on another leaves the clip alone.
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[t].clips.len(), 1);
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Char('"'));
        assert_eq!(app.nav.input_modal.value(), "bd sn", "the clip's own text to edit");
        type_line(&mut app, " hh");
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.tracks[t].clips[0].pattern_text(), Some("bd sn"));
    }

    #[test]
    fn a_synth_reads_note_names_and_refuses_drums() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::Synth);
        type_pattern(&mut app, "bd");
        assert!(said(&app).starts_with("'bd' is a drum at col 1"));
        press(&mut app, KeyCode::Esc);
        type_pattern(&mut app, "c3 e3 <g3 b3>");
        let clip = &app.nav.tracks[t].clips[0];
        assert_eq!(clip.loop_ticks, Some(2 * BAR), "two bars come round");
        let heard: Vec<u8> = clip.notes.iter().map(|n| n.note).collect();
        assert_eq!(heard, [48, 52, 55, 48, 52, 59]);
    }

    #[test]
    fn editing_the_pattern_of_a_held_clip_is_one_undo_step() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd*4");
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.element_locked);
        press(&mut app, KeyCode::Char('"'));
        for _ in 0.."bd*4".len() {
            press(&mut app, KeyCode::Backspace);
        }
        type_line(&mut app, "hh*8");
        press(&mut app, KeyCode::Enter);
        assert_eq!(said(&app), "clip 1 plays the pattern \u{b7} 8 notes a bar");
        assert_eq!(app.nav.tracks[t].clips[0].notes.len(), 8);
        app.perform_undo();
        assert_eq!(app.nav.tracks[t].clips[0].pattern_text(), Some("bd*4"));
        press_ctrl(&mut app, 'r');
        assert_eq!(app.nav.tracks[t].clips[0].pattern_text(), Some("hh*8"));
    }

    #[test]
    fn a_pattern_over_notes_a_player_made_asks_and_no_keeps_them() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        let drawn = vec![NoteSnapshot::new(36, 100, 0, 240), NoteSnapshot::new(38, 90, BAR / 2, 240)];
        app.place_clip(t, Clip::of_notes(0, BAR, drawn.clone()));
        app.nav.track_element = TrackElement::Clip(0);
        type_pattern(&mut app, "hh*4");
        assert!(app.nav.confirm_modal.open);
        assert_eq!(app.nav.confirm_modal.message, "replace clip 1's 2 notes with the pattern?  y/n");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.nav.tracks[t].clips[0].notes, drawn, "no keeps them");
        assert!(app.nav.input_modal.open && app.nav.input_modal.value() == "hh*4", "the text is back in the field");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('y'));
        assert!(app.nav.tracks[t].clips[0].is_pattern());
        app.perform_undo();
        assert_eq!(app.nav.tracks[t].clips[0].notes, drawn, "u gives the drawn notes back");
    }

    #[test]
    fn the_roll_refuses_edits_and_c_prints_to_notes() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd sn");
        app.nav.target_clip(t, 0);
        app.nav.focused_pane = Pane::ClipView;
        app.nav.clip_view.focus = ClipViewFocus::PianoRoll;
        app.nav.clip_view.clip_tab = ClipTab::PianoRoll;
        let before = app.nav.tracks[t].clips[0].notes.clone();
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(said(&app), "clip 1's notes come from its pattern \u{b7} \" edits it \u{b7} c prints it to notes");
        assert_eq!(app.nav.tracks[t].clips[0].notes, before);
        // Moving about still moves.
        press(&mut app, KeyCode::Char('l'));
        assert!(screen(&app, 120, 32).contains("\"bd sn\""), "the roll's header names the text");
        press(&mut app, KeyCode::Char('c'));
        assert!(!app.nav.tracks[t].clips[0].is_pattern());
        assert_eq!(app.nav.tracks[t].clips[0].notes, before, "printed: the same notes");
        assert!(said(&app).starts_with("clip 1 printed to notes"));
        // Now the roll edits it by hand.
        press(&mut app, KeyCode::Char('n'));
        assert!(app.nav.tracks[t].clips[0].notes.len() > before.len());
        app.perform_undo();
        app.perform_undo();
        assert!(app.nav.tracks[t].clips[0].is_pattern(), "u takes the print back");
    }

    #[test]
    fn while_playing_a_new_pattern_lands_on_the_next_bar_line() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd*4");
        app.nav.track_element = TrackElement::Clip(0);
        app.engine.transport.set_position(BAR + BAR / 3);
        app.engine.transport.play();
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char('"'));
        for _ in 0.."bd*4".len() {
            press(&mut app, KeyCode::Backspace);
        }
        type_line(&mut app, "hh*2");
        press(&mut app, KeyCode::Enter);
        assert_eq!(said(&app), "clip 1's pattern lands at bar 3 \u{b7} u puts the old one back");
        // What the engine was told last: the kicks to bar 3, the hats from it.
        let (bd, hh) = (kit_note(&app, t, DrumRole::Kick), kit_note(&app, t, DrumRole::ClosedHat));
        let last = app
            .drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::UpdateClip { clip_index: 0, events, .. } => Some(events),
                _ => None,
            })
            .last()
            .unwrap();
        let ons: Vec<(i64, u8)> = last.iter().filter(|e| e.status & 0xF0 == 0x90 && e.data2 > 0).map(|e| (e.tick, e.data1)).collect();
        let mut want: Vec<(i64, u8)> = (0..8).map(|i| (i * BAR / 4, bd)).collect();
        want.extend((4..8).map(|i| (i * BAR / 2, hh)));
        assert_eq!(ons, want);
        // The clip itself holds the new pattern already — undo, save, the
        // roll all see it.
        assert_eq!(app.nav.tracks[t].clips[0].pattern_text(), Some("hh*2"));
        // Still before the line: nothing more is sent.
        app.poll_pattern_landing();
        assert!(app.drain_mixer_commands().is_empty());
        // Past it: the clip goes whole.
        app.engine.transport.set_position(2 * BAR + 10);
        app.poll_pattern_landing();
        assert!(app.pattern_landing.is_none());
        assert!(app.drain_mixer_commands().iter().any(|c| matches!(c, MixerCommand::UpdateClip { clip_index: 0, .. })));
        app.engine.transport.stop();
    }

    /// Playing before the clip: nothing to land, the clip plays the new
    /// pattern from its start.
    #[test]
    fn a_clip_the_playhead_has_not_reached_takes_the_pattern_at_once() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        app.engine.transport.set_position(4 * BAR);
        type_pattern(&mut app, "bd*4");
        assert_eq!(app.nav.tracks[t].clips[0].start_tick, 4 * BAR);
        app.engine.transport.set_position(BAR / 2);
        app.engine.transport.play();
        press(&mut app, KeyCode::Char('"'));
        type_line(&mut app, " sn");
        press(&mut app, KeyCode::Enter);
        assert_eq!(said(&app), "clip 1 plays the pattern \u{b7} 5 notes a bar");
        assert!(app.pattern_landing.is_none());
        app.engine.transport.stop();
    }

    #[test]
    fn a_linked_copy_plays_the_new_pattern_too() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd*2");
        app.nav.track_element = TrackElement::Clip(0);
        press(&mut app, KeyCode::Enter);
        press_shift(&mut app, 'D');
        assert_eq!(app.nav.tracks[t].clips.len(), 2);
        app.nav.track_element = TrackElement::Clip(0);
        // A held linked pattern clip: c unlinks first, as it always has.
        press(&mut app, KeyCode::Char('"'));
        type_line(&mut app, " sn");
        press(&mut app, KeyCode::Enter);
        let clips = &app.nav.tracks[t].clips;
        assert_eq!(clips[1].pattern_text(), Some("bd*2 sn"), "the copy took it");
        assert!(clips[0].same_content(&clips[1]));
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-pattern-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    #[test]
    fn patterns_save_and_reopen_and_a_song_without_them_writes_nothing_new() {
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        app.place_clip(t, Clip::of_notes(0, BAR, vec![NoteSnapshot::new(36, 100, 0, 240)]));
        let plain = scratch("plain");
        assert!(app.do_save(plain.to_str().unwrap()));
        assert!(!std::fs::read_to_string(&plain).unwrap().contains("\"pattern\""));

        app.nav.track_element = TrackElement::Label;
        type_pattern(&mut app, "bd(3,8) hh*4?");
        let path = scratch("pattern");
        assert!(app.do_save(path.to_str().unwrap()));
        let mut opened = self::app();
        opened.do_load(path.to_str().unwrap());
        let row = opened.nav.tracks.iter().position(|t| t.clips.len() == 2).unwrap();
        let (was, now) = (&app.nav.tracks[t].clips[1], &opened.nav.tracks[row].clips[1]);
        assert_eq!(now.pattern_text(), Some("bd(3,8) hh*4?"));
        assert_eq!(now.notes, was.notes);
        assert_eq!(now.loop_ticks, was.loop_ticks);
        assert!(!opened.nav.tracks[row].clips[0].is_pattern());
    }

    #[test]
    fn a_pattern_exports_as_it_plays() {
        let dir = scratch("export");
        let mut app = app();
        let t = track(&mut app, InstrumentType::DrumRack);
        type_pattern(&mut app, "bd*2 [~ sn] hh*8");
        let _ = t;
        let bass = track(&mut app, InstrumentType::Synth);
        type_pattern(&mut app, "c2 ~ <eb2 g2> c2*2");
        assert_eq!(app.nav.tracks[bass].clips.len(), 1);
        assert!(app.do_save(dir.to_str().unwrap()));
        crate::test_engine_build::tests::hold_song_export_to_playback(&dir, |_| {}, false);
    }

    #[test]
    fn the_field_fits_the_smallest_terminal() {
        let mut app = app();
        track(&mut app, InstrumentType::DrumRack);
        press(&mut app, KeyCode::Char('"'));
        type_line(&mut app, "bd*2 [~ sn] hh*8 <cp [cp cp]> oh(3,8,2) kik");
        for (w, h) in [(60, 16), (40, 10), (20, 6), (1, 1)] {
            let shown = screen(&app, w, h);
            if w == 60 {
                assert!(shown.contains("no drum called 'kik' at col 41"), "{shown}");
            }
        }
        // Space then `"` opens it too.
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('"'));
        assert!(app.nav.input_modal.open);
    }

    #[test]
    fn an_audio_track_says_patterns_play_notes() {
        let mut app = app();
        app.create_audio_track();
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        press(&mut app, KeyCode::Char('"'));
        assert!(!app.nav.input_modal.open);
        assert_eq!(said(&app), "patterns play notes \u{b7} pick an instrument or a drum track");
    }
}
