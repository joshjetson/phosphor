//! The clip loop through the keys: `o` on a held clip, the stretch that
//! makes the repeats, the refusals, undo, and the song file.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift};

    const BEAT: i64 = Transport::PPQ;
    const BAR: i64 = 4 * BEAT;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn said(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    /// A synth track holding one three-bar clip of notes at bar 1, locked.
    fn held_clip() -> (App, usize) {
        let mut app = app();
        app.nav.instrument_modal.cursor = 0;
        let instrument = app.nav.instrument_modal.selected_instrument().unwrap();
        app.create_instrument_track(instrument);
        let ti = app.nav.track_cursor;
        let notes = (0..3).map(|bar| NoteSnapshot::new(60 + bar as u8, 100, bar * BAR, BEAT)).collect();
        app.place_clip(ti, Clip::of_notes(0, 3 * BAR, notes));
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.element_locked = true;
        (app, ti)
    }

    /// Bars of the song, by beats: `Shift+L` is a beat a press.
    fn stretch(app: &mut App, beats: i64) {
        for _ in 0..beats.abs() {
            press_shift(app, if beats > 0 { 'L' } else { 'H' });
        }
    }

    /// The decided journey: shrink to the bar to repeat, `o`, stretch out,
    /// and the clip plays that bar in every repeat; `o` again and the span
    /// stays with the hidden bars back; `u` walks it all back.
    #[test]
    fn o_loops_a_held_clip_and_l_stretches_the_repeats() {
        let (mut app, ti) = held_clip();
        let original = app.nav.tracks[ti].clips[0].clone();
        stretch(&mut app, -8);
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(said(&app), "clip 1 loops 1 bar \u{b7} L stretches it");
        stretch(&mut app, 12);
        assert_eq!(said(&app), "clip length: 16 beats \u{b7} loop \u{d7}4");
        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!(clip.loop_ticks, Some(BAR));
        let heard: Vec<(i64, u8)> = clip.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()).iter().filter(|e| e.status == 0x90).map(|e| (e.tick, e.data1)).collect();
        assert_eq!(heard, vec![(0, 60), (BAR, 60), (2 * BAR, 60), (3 * BAR, 60)]);

        // The engine was told the repeats.
        let sent = app.drain_mixer_commands();
        let last = sent.iter().rev().find_map(|c| match c {
            phosphor_core::mixer::MixerCommand::UpdateClip { events, .. } => Some(events.clone()),
            _ => None,
        });
        assert_eq!(last.unwrap(), app.nav.tracks[ti].clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));

        press(&mut app, KeyCode::Char('o'));
        assert_eq!(said(&app), "clip 1 stops looping \u{b7} its span stays");
        let clip = &app.nav.tracks[ti].clips[0];
        assert_eq!((clip.loop_ticks, clip.length_ticks), (None, 4 * BAR));
        let mut notes = clip.notes.clone();
        notes.sort_by_key(|n| n.start_tick);
        assert_eq!(notes, original.notes, "the hidden bars did not come back exactly");

        // Every step undoes: the loop off, the stretch, the loop on, the
        // shrink — back to the clip as it was.
        for _ in 0..40 {
            press(&mut app, KeyCode::Char('u'));
        }
        assert_eq!(app.nav.tracks[ti].clips[0], original);
        for _ in 0..40 {
            press_ctrl(&mut app, 'r');
        }
        assert_eq!(app.nav.tracks[ti].clips[0].length_ticks, 4 * BAR);
        assert_eq!(app.nav.tracks[ti].clips[0].loop_ticks, None);
    }

    /// Trimming the front of a looped clip is refused, in words, and
    /// changes nothing.
    #[test]
    fn ctrl_h_and_l_wait_for_the_loop_to_be_off() {
        let (mut app, ti) = held_clip();
        press(&mut app, KeyCode::Char('o'));
        let before = app.nav.tracks[ti].clips[0].clone();
        press_ctrl(&mut app, 'l');
        assert_eq!(said(&app), "clip 1 loops \u{b7} o turns it off, then trim");
        press_ctrl(&mut app, 'h');
        assert_eq!(app.nav.tracks[ti].clips[0], before);
    }

    /// An audio clip says it can't loop yet, and stays as it was.
    #[test]
    fn audio_clips_refuse_the_loop() {
        let mut app = app();
        app.create_audio_track();
        let ti = app.nav.track_cursor;
        let take = AudioTake { path: std::path::PathBuf::from("voice.wav"), pcm: None, skip: 0 };
        app.place_clip(ti, Clip::of_audio(0, BAR, AudioClip::of_take(take)));
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        app.nav.element_locked = true;
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(said(&app), "audio clips can't loop yet");
        assert_eq!(app.nav.tracks[ti].clips[0].loop_ticks, None);
    }

    /// A copy of a looped clip loops too.
    #[test]
    fn a_copied_clip_keeps_its_loop() {
        let (mut app, ti) = held_clip();
        stretch(&mut app, -8);
        press(&mut app, KeyCode::Char('o'));
        stretch(&mut app, 4);
        press(&mut app, KeyCode::Char('d'));
        let clips = &app.nav.tracks[ti].clips;
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[1].loop_ticks, Some(BAR));
        assert_eq!(clips[1].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), clips[0].events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("phosphor-clip-loop-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("song.phos")
    }

    /// Saved and opened, a looped clip loops the same; a clip that does not
    /// loop writes no loop at all, so its file reads as it always did.
    #[test]
    fn a_looped_clip_round_trips_and_a_plain_one_writes_nothing_new() {
        let (mut app, ti) = held_clip();
        let plain = scratch("plain");
        assert!(app.do_save(plain.to_str().unwrap()));
        let text = std::fs::read_to_string(&plain).unwrap();
        assert!(!text.contains("loop_ticks"), "a clip that does not loop wrote a loop");

        stretch(&mut app, -8);
        press(&mut app, KeyCode::Char('o'));
        stretch(&mut app, 12);
        let saved = app.nav.tracks[ti].clips[0].clone();
        let looped = scratch("looped");
        assert!(app.do_save(looped.to_str().unwrap()));

        let mut opened = self::app();
        opened.do_load(looped.to_str().unwrap());
        let ti = opened.nav.tracks.iter().position(|t| !t.clips.is_empty()).unwrap();
        let back = &opened.nav.tracks[ti].clips[0];
        assert_eq!(back.loop_ticks, Some(BAR));
        assert_eq!(back.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()), saved.events_for_audio(&phosphor_core::tempo_map::TempoMap::default()));

        // The bars the shrink hid were saved with it: ending the loop in
        // the reopened song gives them back.
        opened.nav.track_cursor = ti;
        opened.nav.track_selected = true;
        opened.nav.track_element = TrackElement::Clip(0);
        opened.nav.element_locked = true;
        press(&mut opened, KeyCode::Char('o'));
        let mut back = opened.nav.tracks[ti].clips[0].notes.clone();
        back.sort_by_key(|n| n.start_tick);
        let mut original = held_clip().0.nav.tracks[ti].clips[0].notes.clone();
        original.sort_by_key(|n| n.start_tick);
        assert_eq!(back, original, "the hidden notes did not survive the save");

        // And the plain file opens as a plain clip.
        opened.do_load(plain.to_str().unwrap());
        let ti = opened.nav.tracks.iter().position(|t| !t.clips.is_empty()).unwrap();
        assert_eq!(opened.nav.tracks[ti].clips[0].loop_ticks, None);
    }
}
