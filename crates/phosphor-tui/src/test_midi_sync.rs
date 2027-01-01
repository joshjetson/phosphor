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
        assert!(follows(&mut app).is_empty(), "told again for another port");
        let text = screen(&app, 100, 30);
        assert!(text.contains("follow TR-8 \u{b7} waiting for clock"), "{text}");
        assert!(text.contains("ext:--.-"), "{text}");
        assert!(said(&app).starts_with("sync: follow TR-8"), "{}", said(&app));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(app.nav.midi_sync.port, None);
        assert_eq!(follows(&mut app), vec![false]);
        assert!(screen(&app, 100, 30).contains("bpm:120"));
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
        assert!(said(&app).starts_with("tempo follows TR-8 \u{b7} Space+G"), "{}", said(&app));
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
