//! Keep what you just played (Space+K), played through the app's own MIDI
//! tap — the route a controller's messages take — and kept through the real
//! keys. No MIDI port is open in a test; the tap is handed what a port's
//! callback would hand it.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;
    use phosphor_app::midi_learn::NO_PORT;
    use phosphor_app::surface::pads::Tap;
    use phosphor_core::mixer::MixerCommand;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_midi::MidiMessage;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_ctrl, press_shift, screen};

    const BEAT: i64 = Transport::PPQ;
    const BAR: i64 = BEAT * 4;
    const MS: u64 = 1_000;

    fn app() -> App {
        App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
    }

    fn synth_app() -> App {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Synth);
        app
    }

    fn now() -> u64 {
        phosphor_midi::clock::now_micros()
    }

    /// Where a stopped phrase's stamps start. The arrival clock starts with
    /// the test process, so a phrase seconds long is laid out ahead of it
    /// rather than waited for: Space+K only reads the gaps between stamps,
    /// and a key closed "now" is never one these tests hold.
    fn ahead() -> u64 {
        now() + 60_000 * MS
    }

    /// One message off a port, arriving at `stamp`.
    fn send(app: &mut App, bytes: [u8; 3], stamp: u64) {
        let mut message = MidiMessage::from_bytes(&bytes).unwrap();
        message.received_micros = Some(stamp);
        app.handle_tap(Tap { message, deck: false, port: NO_PORT });
    }

    /// A note from `at` for `ms` milliseconds, both stamps in the past.
    fn note(app: &mut App, pitch: u8, at: u64, ms: u64) {
        send(app, [0x90, pitch, 100], at);
        send(app, [0x80, pitch, 0], at + ms * MS);
    }

    /// Space, then a capital K.
    fn keep(app: &mut App) {
        press(app, KeyCode::Char(' '));
        press_shift(app, 'K');
    }

    fn status(app: &App) -> String {
        app.live_status().unwrap_or_default().to_string()
    }

    fn notes(app: &App, track: usize) -> Vec<(u8, i64)> {
        let mut out: Vec<(u8, i64)> = app.nav.tracks[track]
            .clips
            .iter()
            .flat_map(|c| c.notes.iter().map(move |n| (n.note, c.start_tick + n.start_tick)))
            .collect();
        out.sort_by_key(|&(note, at)| (at, note));
        out
    }

    #[test]
    fn stopped_a_phrase_becomes_a_clip_at_the_playhead_s_bar() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        app.engine.transport.set_position(2 * BAR);
        let t = ahead();
        note(&mut app, 60, t, 400);
        note(&mut app, 64, t + 500 * MS, 400);
        assert!(app.nav.capture.waiting(now(), |_| true).is_some(), "the keep cell should light");
        let _ = app.drain_mixer_commands();

        keep(&mut app);
        let clips = &app.nav.tracks[track].clips;
        assert_eq!(clips.len(), 1, "{}", status(&app));
        assert_eq!(clips[0].start_tick, 2 * BAR);
        assert_eq!(notes(&app, track), vec![(60, 2 * BAR), (64, 2 * BAR + BEAT)]);
        let name = app.nav.tracks[track].name.clone();
        assert_eq!(status(&app), format!("Kept 1 bar at bar 3 on {name} \u{00b7} u undoes"));
        // The audio thread was told, since it never recorded it.
        let mixer_id = app.nav.tracks[track].mixer_id.unwrap();
        assert!(
            app.drain_mixer_commands().iter().any(|c| matches!(
                c, MixerCommand::UpdateClip { track_id, events, .. } if *track_id == mixer_id && !events.is_empty()
            )),
            "the kept notes never reached the audio thread"
        );
        assert!(app.nav.capture.waiting(now(), |_| true).is_none());

        // Kept once only.
        keep(&mut app);
        assert_eq!(status(&app), "Already kept \u{00b7} play something new first");
        assert_eq!(app.nav.tracks[track].clips.len(), 1);
    }

    #[test]
    fn one_u_takes_it_back_and_ctrl_r_puts_it_back() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        note(&mut app, 60, ahead(), 200);
        keep(&mut app);
        let kept = notes(&app, track);
        assert_eq!(kept.len(), 1);

        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.tracks[track].clips.is_empty(), "one u did not undo the keep");
        press_ctrl(&mut app, 'r');
        assert_eq!(notes(&app, track), kept);
        // Redone, the notes are in the song: not kept twice.
        keep(&mut app);
        assert_eq!(status(&app), "Already kept \u{00b7} play something new first");

        // Undone, they can be kept again — a new step, as in Ableton.
        press(&mut app, KeyCode::Char('u'));
        assert!(app.nav.capture.waiting(now(), |id| app.nav.undo_stack.holds(id)).is_some(), "the keep cell went dark");
        keep(&mut app);
        assert_eq!(notes(&app, track), kept, "{}", status(&app));
        assert_eq!(app.nav.tracks[track].clips.len(), 1);
    }

    /// What a recording pass took is the recorder's: Space+K does not keep
    /// it a second time, and the keep cell stays dark.
    #[test]
    fn a_recorded_pass_is_not_kept_again() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        app.nav.tracks[track].armed = true;
        app.engine.transport.start_loop_record();
        send(&mut app, [0x90, 60, 100], now());
        send(&mut app, [0x80, 60, 0], now());
        app.engine.transport.stop_loop_record();
        assert!(app.nav.capture.waiting(now(), |_| true).is_none(), "the keep cell lit for a recorded pass");
        keep(&mut app);
        assert_eq!(status(&app), "Already kept \u{00b7} play something new first");

        // And while the take is still on its way in from the audio thread.
        note(&mut app, 62, ahead(), 100);
        app.nav.recording_grace = 1;
        keep(&mut app);
        assert_eq!(status(&app), "Recording now \u{00b7} R stops and keeps it");
    }

    #[test]
    fn a_phrase_whose_track_is_gone_says_so() {
        let mut app = synth_app();
        app.nav.capture.set_track(Some(9_999));
        note(&mut app, 60, ahead(), 100);
        keep(&mut app);
        assert_eq!(status(&app), "The track it was played on is gone");
    }

    #[test]
    fn rolling_notes_land_where_they_were_played_and_layer() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        // Something already there, on bar 2.
        app.nav.tracks[track].clips.push(Clip::of_notes(BAR, BAR, vec![phosphor_core::clip::NoteSnapshot {
            note: 48, velocity: 90, start_tick: 0, duration_ticks: BEAT, muted: false,
        }]));
        app.resync_track_clips_to_audio(track, 0);
        app.engine.transport.play();
        // Played as the playhead passed beat 2 of bar 2, then beat 3. The
        // stamps are now: the playhead is where it was played.
        app.engine.transport.set_position(BAR + BEAT);
        send(&mut app, [0x90, 60, 100], now());
        app.engine.transport.set_position(BAR + 2 * BEAT);
        send(&mut app, [0x80, 60, 0], now());
        keep(&mut app);

        let clips = &app.nav.tracks[track].clips;
        assert_eq!(clips.len(), 1, "the keep did not merge into the clip it overlaps");
        let kept = notes(&app, track);
        assert_eq!(kept.len(), 2, "the clip already there lost its note: {kept:?}");
        let (pitch, at) = kept[1];
        assert_eq!(pitch, 60);
        assert!((at - (BAR + BEAT)).abs() <= 2, "landed at {at}, played at {}", BAR + BEAT);
        let name = app.nav.tracks[track].name.clone();
        assert_eq!(status(&app), format!("Kept bar 2 on {name} \u{00b7} 1 note \u{00b7} u undoes"));
    }

    #[test]
    fn looping_keeps_the_last_lap_into_the_loop() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        app.engine.transport.set_loop_range(0, 2 * BAR);
        app.engine.transport.toggle_loop();
        app.engine.transport.play();
        app.engine.transport.set_position(BAR + BEAT);
        send(&mut app, [0x90, 67, 100], now());
        app.engine.transport.set_position(BAR + 2 * BEAT);
        send(&mut app, [0x80, 67, 0], now());
        keep(&mut app);
        let name = app.nav.tracks[track].name.clone();
        assert_eq!(status(&app), format!("Kept the last lap into the loop on {name} \u{00b7} u undoes"));
        let clips = &app.nav.tracks[track].clips;
        assert_eq!((clips[0].start_tick, clips[0].length_ticks), (0, 2 * BAR));
    }

    #[test]
    fn record_quantize_snaps_a_kept_phrase_as_it_does_a_take() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        app.nav.clip_view.piano_roll.record_quantize = Some(GridResolution::Quarter);
        // A beat and a bit late: 600 ms after the first note at 120 BPM.
        let t = ahead();
        note(&mut app, 60, t, 200);
        note(&mut app, 62, t + 600 * MS, 200);
        keep(&mut app);
        assert_eq!(notes(&app, track), vec![(60, 0), (62, BEAT)]);
    }

    #[test]
    fn nothing_played_while_learning_or_practising_is_kept() {
        let mut app = synth_app();
        let t = ahead();
        app.nav.ruler.learn = Some(Default::default());
        note(&mut app, 60, t, 100);
        app.nav.ruler.learn = None;
        app.nav.prog_editor.open = true;
        app.nav.prog_editor.learn_armed = true;
        note(&mut app, 62, t + 200 * MS, 100);
        app.nav.prog_editor.open = false;
        app.nav.prog_editor.learn_armed = false;
        app.nav.practice.open = true;
        note(&mut app, 64, t + 400 * MS, 100);
        app.nav.practice.open = false;
        keep(&mut app);
        assert_eq!(status(&app), "Nothing played yet \u{00b7} play, then Space K");
        assert!(app.nav.tracks[app.nav.track_cursor].clips.is_empty());
    }

    #[test]
    fn nothing_played_in_source_mode_is_kept() {
        let mut app = app();
        app.create_instrument_track(InstrumentType::Sampler);
        app.nav.focused_pane = Pane::ClipView;
        press(&mut app, KeyCode::Char('i'));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.sampler_source.is_some(), "source mode never began");
        note(&mut app, 60, ahead(), 100);
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.sampler_source.is_none(), "source mode never ended");
        keep(&mut app);
        assert_eq!(status(&app), "Nothing played yet \u{00b7} play, then Space K");
    }

    #[test]
    fn the_refusals_say_what_to_do() {
        let mut app = synth_app();
        keep(&mut app);
        assert_eq!(status(&app), "Nothing played yet \u{00b7} play, then Space K");

        note(&mut app, 60, ahead(), 100);
        app.engine.transport.start_loop_record();
        keep(&mut app);
        assert_eq!(status(&app), "Recording now \u{00b7} R stops and keeps it");
        app.engine.transport.stop_loop_record();

        // Played to an audio track: nothing a clip of notes can go on.
        app.create_audio_track();
        note(&mut app, 62, ahead(), 100);
        keep(&mut app);
        assert_eq!(status(&app), "Space K keeps notes \u{00b7} use an instrument track");
    }

    #[test]
    fn a_new_song_forgets_what_was_played() {
        let mut app = synth_app();
        note(&mut app, 60, ahead(), 100);
        app.clear_song(phosphor_core::tempo_map::TempoMap::default());
        app.create_instrument_track(InstrumentType::Synth);
        keep(&mut app);
        assert_eq!(status(&app), "Nothing played yet \u{00b7} play, then Space K");
    }

    #[test]
    fn the_keep_cell_is_on_the_transport_row_and_enter_keeps() {
        let mut app = synth_app();
        let track = app.nav.track_cursor;
        app.nav.focus_pane(Pane::Transport);
        app.nav.transport_ui.element = TransportElement::Record;
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.nav.transport_ui.element, TransportElement::Keep);
        assert!(screen(&app, 120, 32).contains("keep"), "no keep cell on a wide screen");
        // The first to go on the smallest screen — unless the cursor is on it.
        app.nav.transport_ui.element = TransportElement::Bpm;
        let small = screen(&app, 60, 16);
        assert!(!small.lines().next().unwrap_or("").contains("keep"), "{small}");
        app.nav.transport_ui.element = TransportElement::Keep;
        assert!(screen(&app, 60, 16).lines().next().unwrap_or("").contains("keep"));

        note(&mut app, 60, ahead(), 100);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[track].clips.len(), 1, "{}", status(&app));
    }

    /// What you hear is what you get: the kept clip, as the app told its
    /// engine about it, plays the same samples the export renders from the
    /// app's own model of it.
    #[test]
    fn a_kept_clip_plays_what_the_export_renders() {
        use phosphor_app::render::{self, Progress, Song, Span};
        use phosphor_core::mixer::Mixer;

        let mut app = synth_app();
        let t = ahead();
        note(&mut app, 60, t, 300);
        note(&mut app, 64, t + 500 * MS, 300);
        note(&mut app, 67, t + 1_000 * MS, 600);
        keep(&mut app);
        assert_eq!(app.nav.tracks[app.nav.track_cursor].clips.len(), 1, "{}", status(&app));
        let commands = app.drain_mixer_commands();

        let rate = 44_100;
        let tempo = app.engine.transport.tempo_bpm();
        let mut live = render::Engine::with_mixer(rate, render::BLOCK, tempo, |rx, vu, takes| {
            Mixer::new(rx, vu, takes, rate, render::BLOCK)
        });
        for command in commands {
            live.send(command);
        }
        while live.queued() > 0 {
            live.block(0, &[]);
        }
        live.transport.play();
        let end = phosphor_app::timeline::song_end(&app.nav.tracks).expect("the song has an end");
        let compared = app.nav.tempo.frames_between(0, end, rate) as usize * 2;
        let mut played = Vec::new();
        while played.len() < compared {
            played.extend_from_slice(live.block(render::BLOCK, &[]));
        }
        played.truncate(compared);
        assert!(played.iter().filter(|s| s.abs() > 0.01).count() > compared / 20, "playback was silence");

        let song = Song::of(&app.nav);
        let mut exported = Vec::new();
        render::render(&song, Span { start: 0, end, tail: true }, rate, 1, &Progress::default(), |block| {
            exported.extend_from_slice(block);
            Ok(())
        })
        .expect("the export finishes");
        exported.truncate(compared);
        let first_difference = played.iter().zip(&exported).position(|(a, b)| a.to_bits() != b.to_bits());
        assert_eq!(first_difference, None, "the export left playback here");
    }
}
