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
        assert!(shown.contains("-- AUDIO \u{b7} INPUT --"), "no mode tag:\n{shown}");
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
        assert!(shown.contains("UMC404HD 192k not found \u{b7} system default"), "{shown}");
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
