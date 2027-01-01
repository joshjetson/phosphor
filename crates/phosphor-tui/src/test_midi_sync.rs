//! Following a MIDI clock through the real application: `f` on the setup
//! card's MIDI tab, the engine told, the transport's `ext:` tempo, and
//! what the player's tempo, play and record keys do while a master runs
//! the song.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use crate::app::App;
    use crate::test_fx_tape::tests::{press, screen};
    use phosphor_core::mixer::{FollowState, MixerCommand};
    use phosphor_core::EngineConfig;

    /// The app with two MIDI inputs plugged in, the setup card on its MIDI
    /// tab.
    fn app() -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
        app.nav.midi_sync.inputs = vec!["Keystep".into(), "TR-8".into()];
        app.nav.midi_out.ports = vec!["TR-8".into()];
        app.nav.audio_setup.open = true;
        press(&mut app, KeyCode::Tab);
        let _ = app.drain_mixer_commands();
        app
    }

    fn follows(app: &mut App) -> Vec<bool> {
        app.drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::FollowClock(on) => Some(on),
                _ => None,
            })
            .collect()
    }

    fn said(app: &App) -> String {
        app.status_message.as_ref().map(|(m, _)| m.clone()).unwrap_or_default()
    }

    #[test]
    fn f_steps_the_sync_through_the_inputs_and_back_to_internal() {
        let mut app = app();
        assert!(screen(&app, 100, 30).contains("internal \u{b7} the song's own tempo"));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.nav.midi_sync.port.as_deref(), Some("Keystep"));
        assert_eq!(follows(&mut app), vec![true], "the engine was not told");
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.nav.midi_sync.port.as_deref(), Some("TR-8"));
        // Another port is another master: the engine reads it afresh.
        assert_eq!(follows(&mut app), vec![true], "another port was not read afresh");
        let text = screen(&app, 100, 30);
        assert!(text.contains("follow TR-8 \u{b7} waiting for clock"), "{text}");
        assert!(text.contains("ext:--.-"), "{text}");
        assert!(text.contains("f\u{b7}sync") || text.contains("f sync"), "the hint bar does not name f: {text}");
        assert!(said(&app).starts_with("sync: follow TR-8"), "{}", said(&app));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.nav.midi_sync.port, None);
        assert_eq!(follows(&mut app), vec![false]);
        assert!(screen(&app, 100, 30).contains("bpm:120"));
        // F goes straight back from any input.
        press(&mut app, KeyCode::Char('f'));
        let _ = follows(&mut app);
        press(&mut app, KeyCode::Char('F'));
        assert_eq!(app.nav.midi_sync.port, None);
        assert_eq!(follows(&mut app), vec![false]);
        press(&mut app, KeyCode::Char('F'));
        assert_eq!(said(&app), "tempo is already the song's own");
    }

    /// `]` and `}` move the followed input's sync delay, the engine told
    /// and the card showing it; not following, it says to follow first.
    #[test]
    fn the_sync_delay_moves_by_half_a_millisecond() {
        let mut app = app();
        press(&mut app, KeyCode::Char(']'));
        assert_eq!(said(&app), "follow an input first \u{b7} f");
        press(&mut app, KeyCode::Char('f'));
        let _ = app.drain_mixer_commands();
        press(&mut app, KeyCode::Char(']'));
        press(&mut app, KeyCode::Char('}'));
        let delays: Vec<i32> = app
            .drain_mixer_commands()
            .into_iter()
            .filter_map(|c| match c {
                MixerCommand::FollowDelay(us) => Some(us),
                _ => None,
            })
            .collect();
        assert_eq!(delays, vec![500, 5_500]);
        assert_eq!(said(&app), "sync delay +5.5 ms \u{b7} Phosphor plays 5.5 ms later");
        assert!(screen(&app, 100, 30).contains("delay +5.5 ms"));
    }

    /// Following, the tempo is the master's: `+` says so and changes
    /// nothing; the bar reads the master's tempo, red once it is lost.
    #[test]
    fn the_tempo_is_the_masters() {
        let mut app = app();
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Running, Some(12_140));
        let before = app.nav.tempo.clone();
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('+'));
        assert_eq!(app.nav.tempo.tempos(), before.tempos(), "the song's tempo moved");
        assert_eq!(said(&app), "tempo follows TR-8 \u{b7} Space g, Tab, F goes internal");
        assert!(screen(&app, 100, 30).contains("ext:121.4"));
        app.nav.midi_sync.status.set(FollowState::Lost, Some(12_140));
        assert!(screen(&app, 100, 30).contains("ext:121.4 lost"));
        // The smallest screen holds it, whatever the state.
        for state in [FollowState::Waiting, FollowState::Stopped, FollowState::Running, FollowState::Lost] {
            app.nav.midi_sync.status.set(state, Some(17_400));
            for (w, h) in [(60, 16), (61, 17), (20, 5), (1, 1)] {
                let _ = screen(&app, w, h);
            }
            assert!(screen(&app, 60, 16).contains("ext:"), "{state:?} lost the tempo cell at 60x16");
        }
    }

    /// Play while the master runs joins it; while it is stopped, play says
    /// to press play there and R arms for its Start; no count-in ever.
    #[test]
    fn play_and_record_wait_for_the_master() {
        let mut app = app();
        press(&mut app, KeyCode::Esc);
        app.create_instrument_track(crate::state::InstrumentType::Synth);
        app.engine.transport.set_count_in_bars(1);
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Stopped, Some(12_000));
        app.toggle_play_pause();
        assert!(!app.engine.transport.is_playing());
        assert_eq!(said(&app), "TR-8 is stopped \u{b7} press play there");
        app.toggle_loop_record();
        assert!(app.engine.transport.is_recording(), "R did not arm");
        assert!(!app.engine.transport.is_playing() && !app.engine.transport.is_counting_in(), "R started the song");
        assert!(said(&app).contains("starts with TR-8's play"), "{}", said(&app));
        // R again before the master starts: disarmed.
        app.toggle_loop_record();
        assert!(!app.engine.transport.is_recording(), "R again did not disarm");
        app.nav.midi_sync.status.set(FollowState::Running, Some(12_000));
        app.toggle_play_pause();
        // The engine takes the play and comes in on the bar line.
        assert!(app.engine.transport.is_playing());
        assert_eq!(said(&app), "joins TR-8 on the next bar line");
    }

    /// The master's Stop, arriving as the transport stopping under the
    /// app: tidied up as the player's own stop is — hardware notes let go
    /// with the engine's panic among it.
    #[test]
    fn a_stop_from_the_master_is_tidied_up() {
        use std::sync::atomic::Ordering;
        let mut app = app();
        app.follow_clock_from(Some("TR-8".into()), false);
        app.engine.transport.play();
        app.poll_midi_sync();
        // The engine stops the song for the master's Stop, and counts it.
        app.engine.transport.pause();
        app.nav.midi_sync.status.count_stop();
        app.engine.panic_flag.store(false, Ordering::Relaxed);
        app.poll_midi_sync();
        assert!(app.engine.panic_flag.load(Ordering::Relaxed), "the master's stop was not tidied up");
        // Once: the next frame has nothing to tidy.
        app.engine.panic_flag.store(false, Ordering::Relaxed);
        app.poll_midi_sync();
        assert!(!app.engine.panic_flag.load(Ordering::Relaxed));
    }

    /// Play to join a running master: the engine holds the play back to the
    /// bar line, the transport stopped in the meantime — not a stop, so a
    /// live chord held over it keeps sounding.
    #[test]
    fn a_join_waiting_for_its_bar_line_is_not_a_stop() {
        use std::sync::atomic::Ordering;
        let mut app = app();
        press(&mut app, KeyCode::Esc);
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Running, Some(12_000));
        app.poll_midi_sync();
        app.engine.panic_flag.store(false, Ordering::Relaxed);
        app.toggle_play_pause();
        assert!(app.engine.transport.is_playing());
        app.poll_midi_sync();
        // The audio thread takes the play back until the bar line.
        app.engine.transport.pause();
        app.poll_midi_sync();
        assert!(!app.engine.panic_flag.load(Ordering::Relaxed), "a join was taken for a stop and cut the sound");
    }

    /// Back to internal from a master at 121.4 over a song at 120: asked
    /// whether the song takes the master's tempo; yes does, one undo step.
    #[test]
    fn going_internal_offers_the_masters_tempo() {
        let mut app = app();
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Running, Some(12_140));
        press(&mut app, KeyCode::Char('F'));
        assert!(app.nav.confirm_modal.open, "nothing was asked");
        assert!(app.nav.confirm_modal.message.contains("use the master's tempo (121.4)"), "{}", app.nav.confirm_modal.message);
        press(&mut app, KeyCode::Char('y'));
        assert_eq!(app.nav.tempo.centibpm_at(0), 12_140);
        let _ = app.step_back();
        assert_eq!(app.nav.tempo.centibpm_at(0), 12_000, "the tempo change did not undo");
        // A master at the song's tempo: nothing to ask.
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Running, Some(12_001));
        app.sync_internal();
        assert!(!app.nav.confirm_modal.open);
        assert!(said(&app).starts_with("tempo is the song's own again"), "{}", said(&app));
    }

    /// R with re-record on cleared the loop range for a take waiting on the
    /// master's Start; R again before it starts puts the range back.
    #[test]
    fn r_taken_back_before_the_master_starts_restores_the_range() {
        let mut app = crate::test_mouse::app();
        let index = app.nav.track_cursor;
        let clips = app.nav.tracks[index].clips.len();
        app.nav.record_replace = true;
        app.follow_clock_from(Some("TR-8".into()), false);
        app.nav.midi_sync.status.set(FollowState::Stopped, Some(12_000));
        app.toggle_loop_record();
        assert!(app.nav.tracks[index].clips.len() < clips, "re-record cleared nothing");
        app.toggle_loop_record();
        assert!(!app.engine.transport.is_recording());
        assert_eq!(app.nav.tracks[index].clips.len(), clips, "the cleared range did not come back");
        assert!(said(&app).contains("nothing recorded or cleared"), "{}", said(&app));
    }

    /// A clock going out to the master it follows is held, its setting
    /// kept for when the song is back on its own clock.
    #[test]
    fn the_clock_out_to_the_master_is_held() {
        let mut app = app();
        app.nav.midi_out.clock.cycle("TR-8", false);
        app.follow_clock_from(Some("TR-8".into()), false);
        let text = screen(&app, 100, 30);
        assert!(text.contains("held \u{b7} synced"), "{text}");
        app.follow_clock_from(None, false);
        assert!(screen(&app, 100, 30).contains("while playing"));
    }
}
