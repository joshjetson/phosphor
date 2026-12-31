//! Recording the computer's own sound, through the application, on a
//! made-up capture: the input cycle reaching `sys`, the capture starting
//! on the player's actions and stopping when nothing wants it, the Mac's
//! app list, what is said when the system refuses, and `C` on the clip
//! that lands — the chop onto a new sampler, as one step or nothing.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crossterm::event::KeyCode;
    use phosphor_app::audio_track::computer::Trouble;
    use phosphor_core::audio_input::{InputChoice, InputReceiver};
    use phosphor_core::computer_audio::{AppInfo, Availability, FakeComputerAudio, OpenError, Target};
    use phosphor_core::EngineConfig;
    use phosphor_plugin::sample::SamplePcm;

    use crate::app::App;
    use crate::state::*;
    use crate::test_support::{press, press_shift, screen};

    const RATE: u32 = 48_000;

    /// An app on a Mac-like made-up capture with these apps running, an
    /// audio track selected on its input cell, and the engine's end of the
    /// capture's handoff.
    fn rig(apps: &[&str]) -> (App, FakeComputerAudio, crossbeam_channel::Receiver<InputReceiver>, usize) {
        let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: RATE }, false, false);
        app.create_audio_track();
        let fake = FakeComputerAudio::with_apps(apps);
        app.nav.audio_setup.computer.availability = fake.availability.clone();
        app.nav.audio_setup.computer.terminal = "iTerm2".into();
        app.computer_audio = Box::new(fake.clone());
        let (handoff, engine) = crossbeam_channel::bounded(1);
        app.computer_handoff = Some(handoff);
        let index = app.nav.tracks.iter().position(|t| t.is_audio()).unwrap();
        app.nav.track_cursor = index;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Input;
        // The one-time question answered already, but in its own test.
        app.computer_agreed = true;
        (app, fake, engine, index)
    }

    /// The input left resting on `sys` past the moment the capture waits
    /// for: the rest's start moved back, rather than the test sleeping.
    fn rested(app: &mut App) {
        if let Some((track, _)) = app.computer_rest {
            app.computer_rest = Some((track, std::time::Instant::now() - std::time::Duration::from_secs(2)));
        }
        app.follow_computer();
    }

    fn app_info(fake: &FakeComputerAudio, name: &str) -> AppInfo {
        fake.apps.iter().find(|a| a.name == name).cloned().unwrap()
    }

    /// Enter on the input goes on past 1+2 to `sys` and back round to in1
    /// where the computer can be recorded, and never reaches it where it
    /// cannot. Arriving turns monitoring off, the header reads sys, and on
    /// an armed track the capture starts once the input has rested there —
    /// its ring handed to the engine — never on arrival.
    #[test]
    fn the_input_cycle_reaches_sys_and_starts_the_capture() {
        let (mut app, fake, engine, index) = rig(&["Chrome"]);
        assert!(app.nav.tracks[index].armed && app.nav.tracks[index].monitor);
        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut app, KeyCode::Enter);
            seen.push(phosphor_app::audio_track::setup::input_label(app.nav.tracks[index].input));
        }
        assert_eq!(seen, ["in2", "1+2", "sys"]);
        let track = &app.nav.tracks[index];
        assert!(!track.monitor, "monitoring stayed on: the computer would be heard twice");
        assert_eq!(track.handle.as_ref().unwrap().config.input(), InputChoice::Computer, "the engine was not told");
        app.follow_computer();
        assert_eq!(fake.attempts.load(std::sync::atomic::Ordering::Relaxed), 0, "a capture started on arrival");
        rested(&mut app);
        assert_eq!(*fake.opened.lock().unwrap(), [Target::Everything], "the capture did not start");
        assert!(engine.try_recv().is_ok(), "the capture's ring never reached the engine");
        assert!(app.nav.audio_setup.computer.open.is_some());
        let status = app.live_status().unwrap_or_default().to_string();
        assert!(status.contains("all computer audio") && status.contains("o picks an app"), "{status}");
        assert!(status.chars().count() <= phosphor_app::audio_track::computer::BAR_WIDTH, "{status}");
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("sys"), "the header does not say sys:\n{shown}");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[index].input, InputChoice::One, "sys did not step back to in1");
        // Nothing wants the capture now: it stops.
        app.follow_computer();
        assert!(app.computer_capture.is_none() && app.nav.audio_setup.computer.open.is_none(), "the capture ran on");
        // Undo steps the input back to sys, as one step a press.
        app.perform_undo();
        assert_eq!(app.nav.tracks[index].input, InputChoice::Computer);

        let (mut app, _, _engine, index) = rig(&[]);
        app.nav.audio_setup.computer.availability = Availability::Unavailable("no audio (--no-audio)".into());
        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut app, KeyCode::Enter);
            seen.push(phosphor_app::audio_track::setup::input_label(app.nav.tracks[index].input));
        }
        assert_eq!(seen, ["in2", "1+2", "in1"], "sys offered where it can't be had");
    }

    /// Enter stepping an armed track's input past `sys` on its way to in1
    /// starts no capture — no system dialog from a key meant for the next
    /// input — and neither does arming a track already on sys.
    #[test]
    fn passing_through_sys_or_arming_starts_no_capture() {
        let (mut app, fake, _engine, index) = rig(&["Chrome"]);
        for _ in 0..4 {
            press(&mut app, KeyCode::Enter);
        }
        assert_eq!(app.nav.tracks[index].input, InputChoice::One);
        rested(&mut app);
        let attempts = || fake.attempts.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(attempts(), 0, "passing sys started a capture");
        app.nav.tracks[index].input = InputChoice::Computer;
        app.toggle_arm_at(index);
        app.toggle_arm_at(index);
        app.follow_computer();
        assert!(app.nav.tracks[index].armed);
        assert_eq!(attempts(), 0, "arming started a capture");
    }

    /// Before the first capture on a Mac, R asks in words — and records
    /// nothing, starts nothing — until the answer is yes; no leaves it
    /// waiting, and yes starts the capture, which is when macOS asks.
    #[test]
    fn the_first_capture_on_a_mac_asks_first() {
        let (mut app, fake, _engine, index) = rig(&[]);
        app.computer_agreed = false;
        app.nav.tracks[index].input = InputChoice::Computer;
        let attempts = || fake.attempts.load(std::sync::atomic::Ordering::Relaxed);
        app.toggle_loop_record();
        assert!(app.nav.confirm_modal.open && app.nav.confirm_modal.kind == ConfirmKind::ComputerAudio, "R did not ask");
        assert!(!app.engine.transport.is_recording(), "R recorded before the answer");
        assert_eq!(attempts(), 0);
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(attempts(), 0, "no started a capture");
        assert!(app.live_status().is_some_and(|s| s.contains("R asks again")), "{:?}", app.live_status());
        app.toggle_loop_record();
        press(&mut app, KeyCode::Char('y'));
        assert!(app.computer_agreed);
        assert_eq!(attempts(), 1, "yes did not start the capture");
        // Asked once: the next start goes straight on.
        app.toggle_loop_record();
        assert!(!app.nav.confirm_modal.open, "asked a second time");
    }

    /// `o` on sys: the list, all computer audio first and the apps A to
    /// Z, typing narrowing it; Enter picks one app — one undo step — and
    /// the armed track's capture moves to it. Esc backs out with nothing
    /// changed.
    #[test]
    fn o_on_sys_picks_one_app_and_the_capture_follows() {
        let (mut app, fake, engine, index) = rig(&["Spotify", "Chrome", "Safari"]);
        app.nav.tracks[index].input = InputChoice::Computer;
        app.nav.tracks[index].sync_to_audio();
        press(&mut app, KeyCode::Char('o'));
        let picker = app.nav.audio_setup.computer.picker.as_ref().expect("the list did not open");
        let rows: Vec<String> = picker.rows().iter().map(|r| r.words().to_string()).collect();
        assert_eq!(rows, ["all computer audio", "Chrome", "Safari", "Spotify"]);
        let shown = screen(&app, 60, 16);
        assert!(shown.contains("-- SOURCE --"), "no mode tag:\n{shown}");
        assert!(shown.contains("record from") && shown.contains("Safari"), "{shown}");
        press(&mut app, KeyCode::Esc);
        assert!(app.nav.audio_setup.computer.picker.is_none());
        assert_eq!(app.nav.tracks[index].computer, Target::Everything, "Esc changed the choice");

        press(&mut app, KeyCode::Char('o'));
        press(&mut app, KeyCode::Char('s'));
        press(&mut app, KeyCode::Char('p'));
        press(&mut app, KeyCode::Enter);
        let spotify = Target::App(app_info(&fake, "Spotify"));
        assert_eq!(app.nav.tracks[index].computer, spotify);
        assert_eq!(fake.opened.lock().unwrap().last(), Some(&spotify), "the capture did not move to the app");
        assert!(engine.try_recv().is_ok());
        let shown = screen(&app, 100, 30);
        assert!(shown.contains("records Spotify (computer audio)"), "the clip view:\n{shown}");
        app.perform_undo();
        assert_eq!(app.nav.tracks[index].computer, Target::Everything, "the pick was not one undo step");
        // The capture follows the undo on the next frame.
        app.follow_computer();
        assert_eq!(fake.opened.lock().unwrap().last(), Some(&Target::Everything));
    }

    /// Where only everything can be recorded, `o` says so; and a track's
    /// monitoring is refused where the capture holds Phosphor's own sound,
    /// allowed — with a word — where it does not.
    #[test]
    fn one_app_and_monitoring_follow_what_the_system_can_do() {
        let (mut app, _, _engine, index) = rig(&[]);
        app.nav.tracks[index].input = InputChoice::Computer;
        app.nav.tracks[index].monitor = false;
        press(&mut app, KeyCode::Char('i'));
        assert!(app.nav.tracks[index].monitor);
        assert!(app.live_status().is_some_and(|s| s.contains("twice")), "{:?}", app.live_status());
        press(&mut app, KeyCode::Char('i'));
        app.nav.audio_setup.computer.availability = Availability::Ready { picks_apps: false, hears_itself: true };
        press(&mut app, KeyCode::Char('o'));
        assert!(app.nav.audio_setup.computer.picker.is_none());
        assert!(app.live_status().is_some_and(|s| s.contains("Mac only")), "{:?}", app.live_status());
        press(&mut app, KeyCode::Char('i'));
        assert!(!app.nav.tracks[index].monitor, "monitoring a capture that holds Phosphor was allowed");
        assert!(app.live_status().is_some_and(|s| s.contains("feed back")), "{:?}", app.live_status());
    }

    /// The system refusing for want of permission: said in a line that
    /// names the terminal and the way to fix it; the clip view and the
    /// setup card keep saying it; the header cell goes red.
    #[test]
    fn a_refusal_says_how_to_allow_it() {
        let (mut app, mut fake, _engine, index) = rig(&[]);
        fake.refuse = Some(OpenError::NotAllowed);
        app.computer_audio = Box::new(fake);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.nav.tracks[index].input, InputChoice::Computer);
        rested(&mut app);
        let said = app.live_status().unwrap_or_default().to_string();
        assert_eq!(said, "Screen Recording: allow iTerm2, reopen it");
        assert_eq!(app.nav.audio_setup.computer.trouble, Some(Trouble::NotAllowed));
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("Privacy & Security"), "the clip view does not say where:\n{shown}");
        app.open_audio_setup();
        let card = screen(&app, 60, 16);
        assert!(card.contains("not allowed"), "{card}");
    }

    /// An app that is not open: said, looked for again while the track
    /// wants it — in the cheap list of running apps, the capture service
    /// left alone until the app is there — and recorded once it is.
    #[test]
    fn an_app_that_is_not_open_is_looked_for_again() {
        let (mut app, mut fake, _engine, index) = rig(&["Chrome"]);
        let music = AppInfo { id: "app.music".into(), name: "Music".into() };
        app.nav.tracks[index].input = InputChoice::Computer;
        app.nav.tracks[index].computer = Target::App(music.clone());
        app.ensure_computer();
        assert_eq!(app.nav.audio_setup.computer.trouble, Some(Trouble::NotOpen("Music".into())));
        assert!(app.live_status().is_some_and(|s| s.contains("Music isn't open")), "{:?}", app.live_status());
        assert!(app.computer_retry.is_some(), "not looked for again");
        // A second later Music is still not open: the service is not asked.
        let attempts = fake.attempts.load(std::sync::atomic::Ordering::Relaxed);
        app.computer_retry = Some(std::time::Instant::now());
        app.follow_computer();
        assert_eq!(fake.attempts.load(std::sync::atomic::Ordering::Relaxed), attempts, "the service was asked for a closed app");
        assert!(app.computer_retry.is_some(), "it stopped looking");
        // Music opens; the next look finds it.
        fake.apps.push(music.clone());
        app.computer_audio = Box::new(fake.clone());
        app.computer_retry = Some(std::time::Instant::now());
        app.follow_computer();
        assert!(app.computer_capture.is_some(), "Music open and still not recorded");
        assert_eq!(fake.opened.lock().unwrap().last(), Some(&Target::App(music)));
    }

    /// One capture at a time: a track on another app than an armed one is
    /// refused its arm, and told which track to disarm.
    #[test]
    fn two_armed_tracks_on_two_apps_are_refused() {
        let (mut app, fake, _engine, first) = rig(&["Chrome", "Safari"]);
        app.nav.tracks[first].name = "web".into();
        app.nav.tracks[first].input = InputChoice::Computer;
        app.nav.tracks[first].computer = Target::App(app_info(&fake, "Chrome"));
        app.create_audio_track();
        let second = app.nav.track_cursor;
        app.toggle_arm_at(second);
        assert!(!app.nav.tracks[second].armed);
        app.nav.tracks[second].input = InputChoice::Computer;
        app.nav.tracks[second].computer = Target::App(app_info(&fake, "Safari"));
        app.toggle_arm_at(second);
        assert!(!app.nav.tracks[second].armed, "a second app was armed beside the first");
        assert!(app.live_status().is_some_and(|s| s.contains("web") && s.contains("disarm")), "{:?}", app.live_status());
    }

    /// R with only a track on sys armed opens no microphone, and with the
    /// loop on says each lap would be a take.
    #[test]
    fn r_on_sys_starts_the_capture_and_warns_of_the_loop() {
        let (mut app, fake, _engine, index) = rig(&[]);
        app.nav.tracks[index].input = InputChoice::Computer;
        app.nav.loop_editor.enabled = true;
        assert!(app.warn_if_audio_has_no_input());
        assert!(app.live_status().is_some_and(|s| s.contains("a take a lap")), "{:?}", app.live_status());
        assert_eq!(fake.opened.lock().unwrap().len(), 1);
        assert!(app.nav.audio_setup.input.is_none() && app.nav.audio_setup.no_input.is_some(), "R opened the microphone");
    }

    /// A take of the computer landing says how long it is and how to chop
    /// it, in a message that fits.
    #[test]
    fn a_take_of_the_computer_points_at_chop() {
        let (mut app, _, _engine, index) = rig(&[]);
        app.nav.tracks[index].input = InputChoice::Computer;
        app.nav.tracks[index].name = "browser".into();
        let pcm = Arc::new(SamplePcm { data: vec![0.1; 2 * 102 * RATE as usize], channels: 2, sample_rate: RATE as f32 });
        let mixer_id = app.nav.tracks[index].mixer_id.unwrap();
        app.land_audio_take(phosphor_app::audio_track::recorder::Landed {
            track_id: mixer_id,
            start_tick: 0,
            take: AudioTake { path: "audio-1.wav".into(), pcm: Some(pcm), skip: 0 },
        });
        let said = app.live_status().unwrap_or_default().to_string();
        assert_eq!(said, "take on browser \u{b7} 1:42 \u{b7} C chops it \u{b7} u undoes");
    }

    /// Saved and opened: a track on sys keeps its input and its app; one
    /// on all computer audio writes nothing more than its input. Opening
    /// the song starts no capture.
    #[test]
    fn sys_and_its_app_round_trip_through_a_song() {
        let dir = std::env::temp_dir().join(format!("phosphor-computer-song-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut source, fake, _source_engine, index) = rig(&["Chrome"]);
        source.nav.tracks[index].input = InputChoice::Computer;
        source.nav.tracks[index].computer = Target::App(app_info(&fake, "Chrome"));
        let path = dir.join("song.phos");
        assert!(source.do_save(&path.display().to_string()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"computer_app\""), "the app was not kept");
        let (mut app, opened, _engine, _) = rig(&["Chrome"]);
        app.do_load(&path.display().to_string());
        let track = app.nav.tracks.iter().find(|t| t.is_audio()).unwrap();
        assert_eq!(track.input, InputChoice::Computer);
        assert_eq!(track.computer, Target::App(app_info(&fake, "Chrome")));
        app.follow_computer();
        assert!(opened.opened.lock().unwrap().is_empty(), "opening a song started a capture");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An audio track with one clip playing frames `start..` of a take
    /// that counts its frames, the clip held.
    fn chop_rig() -> (App, usize) {
        let (mut app, _, _engine, index) = rig(&[]);
        app.nav.tracks[index].name = "vox".into();
        let data: Vec<f32> = (0..RATE as usize * 2).map(|i| ((i % 4_800) as f32 / 4_800.0) - 0.5).collect();
        let pcm = Arc::new(SamplePcm { data, channels: 1, sample_rate: RATE as f32 });
        let take = AudioTake { path: "audio-1.wav".into(), pcm: Some(pcm), skip: 960 };
        // One bar at 120: two seconds, more than the take holds past its skip.
        app.nav.tracks[index].clips = vec![Clip::of_audio(0, 3840, AudioClip::of_take(take))];
        app.nav.track_element = TrackElement::Clip(0);
        (app, index)
    }

    /// `C` on an audio clip: a sampler track under it, named for it, the
    /// chop screen open on what the clip plays — from its take's skip on.
    /// Esc takes the new track away and leaves the undo history as it was;
    /// `c` lands the slices and the track as one undo step.
    #[test]
    fn c_on_an_audio_clip_chops_it_onto_a_new_sampler() {
        let (mut app, index) = chop_rig();
        let steps = app.nav.undo_stack.done().len();
        let tracks = app.nav.tracks.len();
        press_shift(&mut app, 'C');
        assert_eq!(app.nav.tracks.len(), tracks + 1, "no sampler was made");
        let made = index + 1;
        assert_eq!(app.nav.tracks[made].name, "vox-ch");
        assert_eq!(app.nav.track_cursor, made);
        let chop = app.nav.chop_here().expect("the chop screen did not open on it");
        assert_eq!(chop.plan.source().start_frame, 960, "the chop starts before the clip hears the take");
        assert_eq!(chop.plan.source().end_frame, RATE as u64 * 2, "the chop runs past the take");
        app.engine.panic_flag.store(false, std::sync::atomic::Ordering::Relaxed);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.nav.tracks.len(), tracks, "Esc left the sampler behind");
        assert!(!app.engine.panic_flag.load(std::sync::atomic::Ordering::Relaxed), "letting the chop go cut every sounding note");
        assert_eq!(app.nav.undo_stack.done().len(), steps, "Esc left a step behind");
        assert!(!app.nav.undo_stack.can_redo());

        app.nav.track_cursor = index;
        app.nav.focused_pane = Pane::Tracks;
        app.nav.track_selected = true;
        app.nav.track_element = TrackElement::Clip(0);
        press_shift(&mut app, 'C');
        press(&mut app, KeyCode::Char('c'));
        assert!(app.nav.chop_here().is_none(), "the chop did not land");
        let pads = app.nav.tracks[made].sampler.as_ref().unwrap().sounding_pads();
        assert!(!pads.is_empty(), "no slices on the keys");
        assert_eq!(app.nav.undo_stack.done().len(), steps + 1, "the track and its pads are not one step");
        app.perform_undo();
        assert_eq!(app.nav.tracks.len(), tracks, "one u did not take the sampler back");
    }

    /// A clip synced to the tempo plays a stretched copy of its take: `C`
    /// chops that, from where the clip hears it, not the recording as
    /// made.
    #[test]
    fn c_chops_what_a_synced_clip_plays() {
        let (mut app, index) = chop_rig();
        let audio = app.nav.tracks[index].clips[0].audio.as_mut().unwrap();
        let take = audio.active_take().and_then(|t| t.pcm.clone()).unwrap();
        audio.sync = phosphor_app::stretch::SyncMode::Beats;
        audio.follow = Some(phosphor_app::stretch::Follow {
            key: None,
            pcm: Arc::clone(&take),
            warp: phosphor_dsp::stretch::Warp::constant(take.frames(), 0.5),
            speed: 1.0,
        });
        press_shift(&mut app, 'C');
        let chop = app.nav.chop_here().expect("the chop screen did not open");
        assert_eq!(chop.plan.source().start_frame, 480, "the chop took the recording as made, not the copy the clip plays");
    }

    /// The pictures of the input cycle and the app list for the owner,
    /// when `PHOS_SHOTS` names a folder. Run by hand:
    /// `PHOS_SHOTS=dir cargo test -p phosphor-tui computer_audio_pictures -- --ignored`.
    #[test]
    #[ignore = "writes pictures for review when asked"]
    fn computer_audio_pictures() {
        let Some(dir) = std::env::var_os("PHOS_SHOTS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let shoot = |app: &App, name: &str| {
            for (w, h) in [(140u16, 40u16), (60, 16)] {
                let bytes = crate::test_support::screen_ansi(app, w, h);
                std::fs::write(dir.join(format!("{name}-{w}x{h}.ans")), bytes).unwrap();
            }
        };
        let (mut app, _, _engine, index) = rig(&["Google Chrome", "Safari", "Spotify", "Music", "YouTube Music"]);
        app.nav.tracks[index].name = "browser".into();
        app.nav.clip_view_visible = true;
        shoot(&app, "01-input-in1");
        for _ in 0..3 {
            press(&mut app, KeyCode::Enter);
        }
        shoot(&app, "02-input-sys");
        press(&mut app, KeyCode::Char('o'));
        shoot(&app, "03-app-list");
        press(&mut app, KeyCode::Char('s'));
        shoot(&app, "04-app-list-narrowed");
        press(&mut app, KeyCode::Enter);
        shoot(&app, "05-records-app");
        let (mut app, mut fake, _refused_engine, _) = rig(&[]);
        fake.refuse = Some(OpenError::NotAllowed);
        app.computer_audio = Box::new(fake);
        app.nav.clip_view_visible = true;
        for _ in 0..3 {
            press(&mut app, KeyCode::Enter);
        }
        rested(&mut app);
        shoot(&app, "06-not-allowed");
        app.open_audio_setup();
        shoot(&app, "07-setup-card");
    }
}
