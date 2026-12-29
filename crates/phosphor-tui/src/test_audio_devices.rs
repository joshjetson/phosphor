//! Choosing the input and output devices on the audio setup card, through
//! the application, on made-up device lists — no sound card is opened.

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use phosphor_app::audio_track::devices::{Side, INPUT_KEY};
    use phosphor_app::audio_track::setup::OpenInput;
    use phosphor_core::devices::{DeviceInfo, DeviceList};
    use phosphor_core::EngineConfig;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_shift, screen};

    const RATE: u32 = 48_000;

    /// The owner's desk: the laptop's own microphone and speakers at the
    /// engine's rate, and a four-in, four-out interface — at `umc`.
    fn desk(umc: u32) -> DeviceList {
        DeviceList {
            devices: vec![
                DeviceInfo { name: "MacBook Pro Microphone".into(), inputs: 1, outputs: 0, input_rate: Some(RATE), output_rate: None },
                DeviceInfo { name: "MacBook Pro Speakers".into(), inputs: 0, outputs: 2, input_rate: None, output_rate: Some(RATE) },
                DeviceInfo { name: "UMC404HD 192k".into(), inputs: 4, outputs: 4, input_rate: Some(umc), output_rate: Some(umc) },
            ],
            default_input: Some("MacBook Pro Microphone".into()),
            default_output: Some("MacBook Pro Speakers".into()),
        }
    }

    /// The card open on `devices`, its output the speakers.
    fn card(devices: DeviceList) -> App {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.devices = Box::new(devices);
        app.nav.audio_setup.output = Some("MacBook Pro Speakers".into());
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Char('g'));
        assert!(app.nav.audio_setup.open);
        app
    }

    /// The card's input row takes Enter: the list of every device that
    /// records, the system default first, the one in use marked; Esc backs
    /// out to the card with nothing changed. `O` lists the outputs.
    #[test]
    fn enter_on_the_input_row_lists_the_inputs_and_esc_backs_out() {
        let mut app = card(desk(RATE));
        assert_eq!(app.nav.audio_setup.card_row(), phosphor_app::audio_track::setup::CardRow::Input);
        press(&mut app, KeyCode::Enter);
        let picker = app.nav.audio_setup.picker.as_ref().expect("Enter on the input row opened no list");
        assert_eq!(picker.side, Side::Input);
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("system default \u{b7} MacBook Pro Microphone"), "{shown}");
        assert!(shown.contains("UMC404HD 192k \u{b7} 4 in \u{b7} 48k"), "{shown}");
        assert!(!shown.contains("MacBook Pro Speakers \u{b7}"), "an output in the input list:\n{shown}");
        assert!(shown.contains("-- INPUT --"), "no mode tag:\n{shown}");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.audio_setup.picker.is_none() && app.nav.audio_setup.open, "Esc did not back out to the card");
        assert_eq!(app.nav.audio_setup.chosen.input, None, "Esc chose something");

        // The output row, by j and Enter, and by O.
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.audio_setup.picker.as_ref().map(|p| p.side), Some(Side::Output));
        press(&mut app, KeyCode::Esc);
        press_shift(&mut app, 'O');
        assert_eq!(app.nav.audio_setup.picker.as_ref().map(|p| p.side), Some(Side::Output));
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("UMC404HD 192k \u{b7} 4 out \u{b7} 48k") && !shown.contains("Microphone \u{b7}"), "{shown}");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
        assert!(!app.nav.audio_setup.open, "Esc on the card did not close it");
    }

    /// The owner's case: the interface at another rate than the output.
    /// Choosing it asks, in one line, whether to use it for both; y keeps
    /// it for both, for the next start, and the card says so.
    #[test]
    fn an_input_at_another_rate_offers_its_device_for_both() {
        let mut app = card(desk(44_100));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.confirm_modal.open, "no question");
        assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::BothOnDevice);
        let question = app.nav.confirm_modal.message.clone();
        assert!(question.contains("runs at 44.1k \u{b7} output 48k \u{b7} use it for both? y/n"), "{question}");
        assert!(question.chars().count() <= 60, "{question}");
        assert_eq!(app.nav.audio_setup.chosen.input, None, "chosen before the answer");
        press(&mut app, KeyCode::Char('y'));
        let chosen = &app.nav.audio_setup.chosen;
        assert_eq!((chosen.input.as_deref(), chosen.output.as_deref()), (Some("UMC404HD 192k"), Some("UMC404HD 192k")));
        assert!(app.live_status().is_some_and(|s| s.contains("start Phosphor again")), "{:?}", app.live_status());
        assert_eq!(
            phosphor_app::config::read(INPUT_KEY).and_then(|v| v.as_str().map(str::to_string)).as_deref(),
            Some("UMC404HD 192k"),
            "not kept for this computer"
        );
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("UMC404HD 192k chosen \u{b7} used after a restart"), "the card does not say the output waits:\n{shown}");
    }

    /// No to the question: nothing is chosen, and the fix outside Phosphor
    /// is said.
    #[test]
    fn no_keeps_the_input_and_says_the_other_fix() {
        let mut app = card(desk(44_100));
        press(&mut app, KeyCode::Char('i'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('n'));
        assert!(!app.nav.confirm_modal.open);
        assert_eq!(app.nav.audio_setup.chosen, phosphor_app::audio_track::devices::Chosen::default());
        assert!(app.live_status().is_some_and(|s| s.starts_with("input kept") && s.contains("one rate")), "{:?}", app.live_status());
        assert!(app.pending_both.is_none());
    }

    /// A chosen device that is not plugged in is listed red and cannot be
    /// picked until it is back; the choice is kept.
    #[test]
    fn a_device_not_plugged_in_is_listed_and_not_picked() {
        let mut list = desk(RATE);
        list.devices.retain(|d| !d.name.starts_with("UMC"));
        let mut app = card(list);
        app.nav.audio_setup.chosen.input = Some("UMC404HD 192k".into());
        app.nav.audio_setup.chosen.input_missing = true;
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("UMC404HD 192k unavailable \u{b7} system default"), "{shown}");
        press(&mut app, KeyCode::Enter);
        let picker = app.nav.audio_setup.picker.as_ref().unwrap();
        assert_eq!(picker.current().map(|r| r.text.as_str()), Some("UMC404HD 192k (gone)"), "the cursor is not on the choice");
        press(&mut app, KeyCode::Enter);
        assert!(app.nav.audio_setup.picker.is_some(), "a missing device closed the list");
        assert!(app.live_status().is_some_and(|s| s.contains("not plugged in")), "{:?}", app.live_status());
        assert_eq!(app.nav.audio_setup.chosen.input.as_deref(), Some("UMC404HD 192k"), "the choice was lost");
    }

    /// With no sound this run, an output at the engine's rate is kept and
    /// said so — nothing opens.
    #[test]
    fn an_output_chosen_with_no_sound_is_kept() {
        let mut app = card(desk(RATE));
        press_shift(&mut app, 'O');
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.audio_setup.chosen.output.as_deref(), Some("UMC404HD 192k"));
        assert!(app.live_status().is_some_and(|s| s.contains("no sound this run")), "{:?}", app.live_status());
        assert!(app.nav.audio_setup.picker.is_none());
    }

    /// On a four-input interface, Enter on a track's input goes on past 1+2
    /// to in3, in4 and 3+4, and back round; on a two-input one it stays
    /// round the first three.
    #[test]
    fn a_four_input_interface_widens_the_tracks_input_cycle() {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.create_audio_track();
        let index = app.nav.tracks.iter().position(|t| t.is_audio()).unwrap();
        let (_, _, status) = phosphor_core::audio_input::wide_input_ring(RATE, 4);
        app.nav.audio_setup.input = Some(OpenInput { name: "UMC404HD 192k".into(), channels: 4, status });
        app.nav.track_cursor = index;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Input;
        let mut seen = Vec::new();
        for _ in 0..6 {
            press(&mut app, KeyCode::Enter);
            seen.push(phosphor_app::audio_track::setup::input_label(app.nav.tracks[index].input));
        }
        assert_eq!(seen, ["in2", "1+2", "in3", "in4", "3+4", "in1"]);
        app.nav.audio_setup.input.as_mut().unwrap().channels = 2;
        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut app, KeyCode::Enter);
            seen.push(phosphor_app::audio_track::setup::input_label(app.nav.tracks[index].input));
        }
        assert_eq!(seen, ["in2", "1+2", "in1"]);
    }

    /// The card and its lists at the smallest supported size and odd ones:
    /// nothing panics, and the list keeps its cursor's line in view.
    #[test]
    fn the_card_and_its_lists_draw_at_every_size() {
        let mut app = card(desk(44_100));
        let (_, _, status) = phosphor_core::audio_input::wide_input_ring(RATE, 4);
        app.nav.audio_setup.input = Some(OpenInput { name: "UMC404HD 192k".into(), channels: 4, status });
        for (w, h) in [(60, 16), (140, 40), (20, 5), (1, 1), (61, 17)] {
            let _ = screen(&app, w, h);
        }
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("in 4"), "the fourth input's meter:\n{shown}");
        press(&mut app, KeyCode::Char('i'));
        for _ in 0..5 {
            press(&mut app, KeyCode::Char('j'));
        }
        for (w, h) in [(60, 16), (140, 40), (20, 5), (1, 1)] {
            let _ = screen(&app, w, h);
        }
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("UMC404HD"), "the cursor's line scrolled away:\n{shown}");
    }

    /// The made-up desk with one device that is there but will not open —
    /// busy in another application.
    struct Busy(DeviceList, &'static str);

    impl phosphor_core::devices::AudioDevices for Busy {
        fn list(&self) -> DeviceList {
            self.0.clone()
        }

        fn open_input(&self, rate: u32, name: Option<&str>) -> Result<phosphor_core::cpal_input::Opened, String> {
            if name == Some(self.1) {
                return Err(format!("{} is busy", self.1));
            }
            self.0.open_input(rate, name)
        }
    }

    /// The card open with a stand-in for the engine's input handoff, so
    /// inputs open — on the made-up list, with no stream behind them.
    fn card_with_input(devices: impl phosphor_core::devices::AudioDevices + 'static) -> (App, crossbeam_channel::Receiver<phosphor_core::audio_input::InputReceiver>) {
        let mut app = card(DeviceList::default());
        app.devices = Box::new(devices);
        let (handoff, engine) = crossbeam_channel::bounded(1);
        app.input_handoff = Some(handoff);
        (app, engine)
    }

    /// An input that will not open is not kept: the one there was keeps
    /// running, and nothing is saved to fail again at every launch.
    #[test]
    fn an_input_that_will_not_open_is_not_kept() {
        let (mut app, engine) = card_with_input(Busy(desk(RATE), "UMC404HD 192k"));
        app.choose_input(None);
        let _ = engine.try_recv();
        assert_eq!(app.nav.audio_setup.input.as_ref().map(|i| i.name.as_str()), Some("MacBook Pro Microphone"));
        app.choose_input(Some("UMC404HD 192k".into()));
        assert!(app.live_status().is_some_and(|s| s.contains("busy")), "{:?}", app.live_status());
        assert_eq!(app.nav.audio_setup.chosen.input, None, "a device that would not open was saved");
        assert_eq!(app.nav.audio_setup.input.as_ref().map(|i| i.name.as_str()), Some("MacBook Pro Microphone"), "the working input was lost");
    }

    /// A saved input that is plugged in but will not open when something
    /// first wants the input gives way to the system default, red on the
    /// card, the choice kept — never no input.
    #[test]
    fn a_saved_input_that_will_not_open_falls_back_to_the_default() {
        let (mut app, _engine) = card_with_input(Busy(desk(RATE), "UMC404HD 192k"));
        app.nav.audio_setup.input = None;
        app.nav.audio_setup.chosen.input = Some("UMC404HD 192k".into());
        assert!(app.ensure_input(), "no input because of a preference");
        assert_eq!(app.nav.audio_setup.input.as_ref().map(|i| i.name.as_str()), Some("MacBook Pro Microphone"));
        assert!(app.nav.audio_setup.chosen.input_missing);
        assert_eq!(app.nav.audio_setup.chosen.input.as_deref(), Some("UMC404HD 192k"), "the choice was lost");
        assert!(screen(&app, 100, 30).contains("UMC404HD 192k unavailable \u{b7} system default"));
        // Now at another rate: the same.
        let mut moved = desk(44_100);
        moved.default_input = Some("MacBook Pro Microphone".into());
        let (mut app, _engine) = card_with_input(moved);
        app.nav.audio_setup.chosen.input = Some("UMC404HD 192k".into());
        assert!(app.ensure_input());
        assert!(app.nav.audio_setup.chosen.input_missing);
    }

    /// Each input keeps its own latency nudge: moving to another device
    /// does not carry it over, and coming back finds it.
    #[test]
    fn the_latency_nudge_stays_with_its_input() {
        let mut list = desk(RATE);
        for d in &mut list.devices {
            d.name = d.name.replace("MacBook Pro", "Nudge Test");
        }
        list.default_input = Some("Nudge Test Microphone".into());
        let (mut app, engine) = card_with_input(list);
        app.choose_input(None);
        let _ = engine.try_recv();
        let first = app.nav.audio_setup.nudge_ms;
        for _ in 0..3 {
            press(&mut app, KeyCode::Char('l'));
        }
        assert_eq!(app.nav.audio_setup.nudge_ms, first + 3);
        app.choose_input(Some("UMC404HD 192k".into()));
        let _ = engine.try_recv();
        assert_eq!(app.nav.audio_setup.nudge_ms, 0, "the nudge carried over to another input");
        app.choose_input(Some("Nudge Test Microphone".into()));
        assert_eq!(app.nav.audio_setup.nudge_ms, first + 3, "the input's own nudge was lost");
    }

    /// In a 60-column terminal the device list's mode tag fits its cell,
    /// with room before the first hint.
    #[test]
    fn the_device_list_mode_tag_fits_sixty_columns() {
        let mut app = card(desk(RATE));
        for open in ['i', 'O'] {
            if open == 'O' {
                press_shift(&mut app, 'O');
            } else {
                press(&mut app, KeyCode::Char('i'));
            }
            let shown = screen(&app, 60, 16);
            let bar = shown.lines().last().unwrap();
            let tag = if open == 'i' { "-- INPUT -- " } else { "-- OUTPUT -- " };
            assert!(bar.contains(tag), "the tag ran into the hints: {bar:?}");
            press(&mut app, KeyCode::Esc);
        }
    }

    /// The card's pictures for the owner, when `PHOS_SHOTS` names a folder:
    /// each screen as the terminal's own bytes, for a picture to be made
    /// of. Run by hand: `PHOS_SHOTS=dir cargo test -p phosphor-tui card_pictures -- --ignored`.
    #[test]
    #[ignore = "writes pictures for review when asked"]
    fn card_pictures() {
        let Some(dir) = std::env::var_os("PHOS_SHOTS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let shoot = |app: &App, name: &str| {
            for (w, h) in [(140u16, 40u16), (60, 16)] {
                let bytes = crate::test_support::screen_ansi(app, w, h);
                std::fs::write(dir.join(format!("{name}-{w}x{h}.ans")), bytes).unwrap();
            }
        };
        let mut app = card(desk(44_100));
        let (_, _, status) = phosphor_core::audio_input::wide_input_ring(RATE, 1);
        app.nav.audio_setup.input = Some(OpenInput { name: "MacBook Pro Microphone".into(), channels: 1, status });
        shoot(&app, "01-card");
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        shoot(&app, "02-input-list");
        press(&mut app, KeyCode::Enter);
        shoot(&app, "03-rate-question");
        press(&mut app, KeyCode::Char('y'));
        shoot(&app, "04-both-next-start");
        let mut app = card(desk(RATE));
        let (_, _, status) = phosphor_core::audio_input::wide_input_ring(RATE, 4);
        app.nav.audio_setup.input = Some(OpenInput { name: "UMC404HD 192k".into(), channels: 4, status });
        shoot(&app, "05-four-inputs");
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Enter);
        shoot(&app, "06-output-list");
        let mut list = desk(RATE);
        list.devices.retain(|d| !d.name.starts_with("UMC"));
        let mut app = card(list);
        app.nav.audio_setup.chosen.input = Some("UMC404HD 192k".into());
        app.nav.audio_setup.chosen.input_missing = true;
        shoot(&app, "07-unplugged");
        press(&mut app, KeyCode::Enter);
        shoot(&app, "08-unplugged-list");
    }
}
