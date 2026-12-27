//! A note held on a CS-80 while the player selects another track — a
//! return, through the keys or the mouse — ends on the CS-80 when its key
//! comes up, and the CS-80 falls silent. Driven through the real `App`
//! and the real `Mixer`, the CS-80 itself making the sound, measured off
//! the mixer's output rather than heard.

#[cfg(test)]
mod tests {
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton, MouseEventKind};
    use phosphor_app::state::{InstrumentType, Pane, TrackElement};
    use phosphor_core::mixer::Mixer;
    use phosphor_core::transport::Transport;
    use phosphor_core::EngineConfig;
    use phosphor_midi::MidiMessage;

    use crate::app::App;
    use crate::test_mouse::{frame, mouse, spot};
    use crate::test_sequencer::bridge;
    use crate::test_support::{press, press_ctrl};
    use crate::ui::hit::Target;

    const BLOCK: usize = 512;
    const RATE: usize = 44_100;
    /// Quieter than this is silence: some 100 dB down.
    const SILENT: f32 = 1e-5;

    /// A CS-80 track selected so the keys play it, and an empty return
    /// below it. Answers the two rows.
    fn rig() -> (App, usize, usize) {
        let mut app = App::new(EngineConfig { buffer_size: BLOCK as u32, sample_rate: RATE as u32 }, false, false);
        app.create_instrument_track(InstrumentType::Cs80);
        let cs80 = app.nav.track_cursor;
        let slot = app.create_return().expect("no room for a return");
        let ret = app.nav.return_row(slot).unwrap();
        select_by_keys(&mut app, cs80);
        assert!(app.nav.tracks[cs80].is_midi_target(), "the CS-80 was not the live target");
        (app, cs80, ret)
    }

    /// Select `row` the way a player does from the track list: Esc, the
    /// cursor walked there with j or k, Enter.
    fn select_by_keys(app: &mut App, row: usize) {
        app.nav.focus_pane(Pane::Tracks);
        press(app, KeyCode::Esc);
        while app.nav.track_cursor < row {
            press(app, KeyCode::Char('j'));
        }
        while app.nav.track_cursor > row {
            press(app, KeyCode::Char('k'));
        }
        press(app, KeyCode::Enter);
        assert_eq!(app.nav.track_cursor, row);
    }

    /// The loudest sample of `seconds` of the mix, with `live` played into
    /// the first block.
    fn loudest(mixer: &mut Mixer, transport: &Transport, live: &[MidiMessage], seconds: f32) -> f32 {
        let mut output = vec![0.0f32; BLOCK * 2];
        let mut peak = 0.0f32;
        let blocks = (seconds * RATE as f32 / BLOCK as f32).ceil() as usize;
        for i in 0..blocks {
            mixer.process(&mut output, if i == 0 { live } else { &[] }, transport);
            peak = peak.max(output.iter().fold(0.0, |a, s| a.max(s.abs())));
        }
        peak
    }

    fn msg(bytes: [u8; 3]) -> MidiMessage {
        MidiMessage::from_bytes(&bytes).unwrap()
    }

    /// What the app's live door sent since last asked, as the ring hands
    /// it to the mixer.
    fn sent(app: &mut App) -> Vec<MidiMessage> {
        app.live_sent.drain(..).map(msg).collect()
    }

    /// The owner's report, from a controller: a key held on the CS-80, a
    /// return selected, the key let go. The CS-80 lets go too.
    #[test]
    fn a_cs80_key_released_after_selecting_a_return_falls_silent() {
        let (mut app, _, ret) = rig();
        let (mut mixer, _tx, transport) = bridge(&app);
        assert!(loudest(&mut mixer, &transport, &[msg([0x90, 60, 110])], 0.5) > 0.01, "the CS-80 never sounded");
        select_by_keys(&mut app, ret);
        assert!(app.nav.tracks.iter().all(|t| !t.is_midi_target()), "a return took the keys");
        // The note keeps sounding under the held key: selecting is not a cut.
        assert!(loudest(&mut mixer, &transport, &[], 0.2) > 0.01, "selecting the return cut the held note");
        loudest(&mut mixer, &transport, &[msg([0x80, 60, 0])], 4.0);
        let after = loudest(&mut mixer, &transport, &[], 0.5);
        assert!(after < SILENT, "the CS-80 droned on at {after} after its key came up");
    }

    /// The same measure without the release: the note would still be
    /// sounding, so the silence above is the release's doing.
    #[test]
    fn without_the_release_the_cs80_is_still_sounding() {
        let (mut app, _, ret) = rig();
        let (mut mixer, _tx, transport) = bridge(&app);
        loudest(&mut mixer, &transport, &[msg([0x90, 60, 110])], 0.5);
        select_by_keys(&mut app, ret);
        loudest(&mut mixer, &transport, &[], 4.0);
        assert!(loudest(&mut mixer, &transport, &[], 0.5) > 0.01, "the held note died on its own");
    }

    /// The computer keyboard, the return clicked with the mouse while the
    /// key is down, then the key let go.
    #[test]
    fn a_computer_key_held_across_a_click_on_a_return_ends_on_the_cs80() {
        let (mut app, _, ret) = rig();
        let (mut mixer, _tx, transport) = bridge(&app);
        press_ctrl(&mut app, 'k');
        assert!(app.nav.computer_keys.on);
        app.nav.computer_keys.releases = true;
        press(&mut app, KeyCode::Char('a'));
        let struck = sent(&mut app);
        assert_eq!(struck.len(), 1, "the key sent {struck:?}");
        assert!(loudest(&mut mixer, &transport, &struck, 0.5) > 0.01, "the CS-80 never sounded");
        frame(&mut app);
        let at = spot(&app, Target::Track(ret, TrackElement::Label));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at, KeyModifiers::NONE);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), at, KeyModifiers::NONE);
        assert!(app.nav.tracks.iter().all(|t| !t.is_midi_target()), "the click left a track the target");
        app.handle_event(Event::Key(KeyEvent {
            code: KeyCode::Char('a'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        }));
        let released = sent(&mut app);
        loudest(&mut mixer, &transport, &released, 4.0);
        let after = loudest(&mut mixer, &transport, &[], 0.5);
        assert!(after < SILENT, "the CS-80 droned on at {after} after its key came up");
    }

    /// The sustain pedal down on the CS-80, a return selected, then the key
    /// and the pedal let go: the pedal lifts on the CS-80.
    #[test]
    fn a_pedal_held_across_the_switch_lifts_on_the_cs80() {
        let (mut app, _, ret) = rig();
        let (mut mixer, _tx, transport) = bridge(&app);
        loudest(&mut mixer, &transport, &[msg([0x90, 60, 110]), msg([0xB0, 64, 127])], 0.5);
        select_by_keys(&mut app, ret);
        loudest(&mut mixer, &transport, &[msg([0x80, 60, 0])], 0.5);
        assert!(loudest(&mut mixer, &transport, &[], 0.2) > 0.01, "the pedal stopped holding the note");
        loudest(&mut mixer, &transport, &[msg([0xB0, 64, 0])], 4.0);
        let after = loudest(&mut mixer, &transport, &[], 0.5);
        assert!(after < SILENT, "the CS-80 droned on at {after} after the pedal came up");
    }

    /// Another instrument selected while the key is held: the new presses
    /// play it, and the old key still ends on the CS-80.
    #[test]
    fn a_second_instrument_takes_new_presses_and_the_cs80_still_lets_go() {
        let (mut app, cs80, _) = rig();
        app.create_instrument_track(InstrumentType::Synth);
        let synth = app.nav.track_cursor;
        select_by_keys(&mut app, cs80);
        let (mut mixer, _tx, transport) = bridge(&app);
        loudest(&mut mixer, &transport, &[msg([0x90, 60, 110])], 0.5);
        select_by_keys(&mut app, synth);
        assert!(app.nav.tracks[synth].is_midi_target() && !app.nav.tracks[cs80].is_midi_target());
        loudest(&mut mixer, &transport, &[msg([0x80, 60, 0])], 4.0);
        let after = loudest(&mut mixer, &transport, &[], 0.5);
        assert!(after < SILENT, "the CS-80 droned on at {after} after its key came up");
        assert!(loudest(&mut mixer, &transport, &[msg([0x90, 64, 110])], 0.5) > 0.01, "the new track never played");
    }

    /// The track deleted while its key is held: nothing is left sounding,
    /// and the key coming up afterwards reaches nothing.
    #[test]
    fn deleting_the_track_under_a_held_key_leaves_nothing_sounding() {
        let (mut app, cs80, _) = rig();
        let (mut mixer, tx, transport) = bridge(&app);
        loudest(&mut mixer, &transport, &[msg([0x90, 60, 110])], 0.5);
        app.remove_track(cs80);
        for command in app.drain_mixer_commands() {
            tx.send(command).unwrap();
        }
        loudest(&mut mixer, &transport, &[msg([0x80, 60, 0])], 1.0);
        let after = loudest(&mut mixer, &transport, &[], 0.5);
        assert!(after < SILENT, "the deleted track droned on at {after}");
    }
}
