//! The playground's set, driven by its keys through the real engine: a
//! chain that brings the next circle in and mixes into it, every chain
//! edit undone, a link rehearsed in the headphones, a file's beat one
//! found and landed on the bar, and the set recorded as it was heard.

use crossterm::event::KeyCode;

use phosphor_app::playground::decks::Deck;
use phosphor_core::cue::CueRoute;
use phosphor_core::mixer::playground::{PlayerId, Quantum};

use crate::app::App;
use crate::test_playground::{song, with_circles, Rig};
use crate::test_support::{press, press_ctrl};

/// A scratch folder of the test's own.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-playground-set-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Link circle 0 into circle 1 by its keys, and give the link a quick
/// transition: once round, coming in at its end, a one-bar mix.
fn link_quickly(app: &mut App) {
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Char('L'));
    press(app, KeyCode::Char('l'));
    press(app, KeyCode::Enter);
    assert!(app.nav.playground.slots[0].link.is_some(), "L and Enter linked nothing");
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Char('t'));
    for (key, times) in [('j', 3), ('l', 8), ('H', 3)] {
        for _ in 0..times {
            press(app, KeyCode::Char(key));
        }
    }
    press(app, KeyCode::Enter);
    let link = app.nav.playground.slots[0].link.unwrap();
    assert_eq!((link.plays, link.start, link.mix), (1, 0, 1));
}

/// Every chain edit is one `u`, and Ctrl+R puts it back: the link, the
/// held transition as one step, the unlink; Esc on a held transition puts
/// it back as it was.
#[test]
fn every_chain_edit_undoes() {
    let mut app = song();
    with_circles(&mut app);
    let links = |app: &App| app.nav.playground.slots.iter().map(|s| s.link).collect::<Vec<_>>();
    let none = links(&app);
    link_quickly(&mut app);
    let quick = links(&app);
    press(&mut app, KeyCode::Char('u'));
    let linked = links(&app);
    assert_ne!(linked, quick, "the transition was not one step");
    assert!(linked[0].is_some());
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(links(&app), none, "the link was not one step");
    press_ctrl(&mut app, 'r');
    press_ctrl(&mut app, 'r');
    assert_eq!(links(&app), quick);
    // Esc on a held transition puts it back.
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('L'));
    press(&mut app, KeyCode::Esc);
    assert_eq!(links(&app), quick, "Esc kept the held change");
    // The unlink asks, and undoes.
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Char('d'));
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.playground.slots[0].link.is_none());
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(links(&app), quick);
}

/// A chained circle on deck A brings the next in on deck B when its time
/// is up, the link's mix runs, and B becomes A — the set playing itself.
#[test]
fn a_chain_plays_itself_through_the_engine() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    link_quickly(&mut rig.app);
    let app = &mut rig.app;
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Enter);
    let (first, second) = (app.nav.playground.slots[0].id, app.nav.playground.slots[1].id);
    rig.run(0.5);
    assert_eq!(rig.app.nav.playground.meter.view(PlayerId::A).slot, Some(first));
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.on(PlayerId::B), Some(second), "the next was not placed as soon as A was heard");
    assert_eq!(pg.meter.view(PlayerId::B).slot, None, "the next came in early");
    // One bar at 120 is two seconds, on the engine's own clock: the
    // screen's frames may come as slowly as they like.
    for _ in 0..80 {
        if rig.app.nav.playground.player_of(Deck::A) == PlayerId::B {
            break;
        }
        rig.run(0.1);
    }
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.player_of(Deck::A), PlayerId::B, "B never became A");
    assert_eq!(pg.meter.view(PlayerId::B).slot, Some(second), "the next is not on air");
    assert_eq!(pg.on(PlayerId::A), None, "the circle mixed out of still plays");
}

/// Once the next has come in, an edit of the link, its Esc, its undo and
/// an unlink leave it, its mix and the crossfader alone: the mix runs on
/// and B becomes A as it would have.
#[test]
fn a_landed_next_is_left_alone() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    link_quickly(&mut rig.app);
    rig.app.nav.playground_screen.cursor = 0;
    press(&mut rig.app, KeyCode::Enter);
    let second = rig.app.nav.playground.slots[1].id;
    for _ in 0..60 {
        if rig.app.nav.playground.meter.view(PlayerId::B).slot == Some(second) {
            break;
        }
        rig.run(0.1);
    }
    rig.run(0.2);
    assert!(rig.app.nav.playground.meter.mix().is_some(), "the link's mix did not begin");
    let edits: [&[KeyCode]; 4] = [
        &[KeyCode::Char('t'), KeyCode::Char('l'), KeyCode::Enter],
        &[KeyCode::Char('t'), KeyCode::Char('L'), KeyCode::Esc],
        &[KeyCode::Char('u')],
        &[KeyCode::Char('t'), KeyCode::Char('d'), KeyCode::Char('y')],
    ];
    for keys in edits {
        let before = rig.app.nav.playground.meter.mix().unwrap_or(1.0);
        for &key in keys {
            press(&mut rig.app, key);
        }
        rig.run(0.1);
        let pg = &rig.app.nav.playground;
        assert_eq!(pg.meter.view(PlayerId::B).slot, Some(second), "{keys:?} took the next off the room");
        assert!(pg.meter.mix().is_none_or(|m| m > before), "{keys:?} froze the mix at {before}");
    }
    for _ in 0..40 {
        if rig.app.nav.playground.player_of(Deck::A) == PlayerId::B {
            break;
        }
        rig.run(0.1);
    }
    assert_eq!(rig.app.nav.playground.player_of(Deck::A), PlayerId::B, "the mix never finished");
}

/// A next still waiting for its moment comes off when deck A lets go of
/// the circle it follows: it never comes in at once, or at a moment that
/// no longer means anything.
#[test]
fn a_waiting_next_goes_with_its_leader() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    link_quickly(&mut rig.app);
    let link = rig.app.nav.playground.slots[0].link.unwrap();
    rig.app.nav.playground.slots[0].link = Some(phosphor_app::playground::chain::Link { plays: 4, ..link });
    rig.app.nav.playground_screen.cursor = 0;
    press(&mut rig.app, KeyCode::Enter);
    rig.run(0.5);
    let second = rig.app.nav.playground.slots[1].id;
    assert_eq!(rig.app.nav.playground.on(PlayerId::B), Some(second), "the next was not placed");
    // Waiting, the mix says when the next comes, not "mixing 0%": four
    // one-bar times round at 120, less the half second gone.
    let song = phosphor_app::playground::Song { tracks: &rig.app.nav.tracks, tempo: &rig.app.nav.tempo };
    let next_in = rig.app.nav.playground.next_in(song).expect("no wait shown");
    assert!((next_in - 7.5).abs() < 0.1, "next in {next_in}");
    press(&mut rig.app, KeyCode::Char('x'));
    rig.run(4.0);
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.meter.view(PlayerId::A).slot, None, "x did not stop the circle");
    assert_eq!(pg.meter.view(PlayerId::B).slot, None, "the next came in without its leader");
    assert_eq!(pg.on(PlayerId::B), None);
    assert!(pg.mix_progress().is_none());
}

/// A chain into a circle of the track deck A is playing is refused, said,
/// and leaves no mix waiting for ever.
#[test]
fn a_chain_into_the_track_on_air_stops_and_says_so() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    let app = &mut rig.app;
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Char('y'));
    press(app, KeyCode::Char('p'));
    assert_eq!(app.nav.playground.slots.len(), 3);
    app.nav.playground.link(0, 1).unwrap();
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Enter);
    rig.run(0.5);
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.on(PlayerId::B), None, "the next was placed onto its own track");
    assert!(pg.mix_progress().is_none(), "a mix waits on a next that will never come");
    let said = rig.app.live_status().unwrap_or_default().to_string();
    assert!(said.contains("the chain stops"), "{said}");
}

/// `E` rehearses a link in the headphones, never on the main; refused
/// with the cue going nowhere; `E` again stops it.
#[test]
fn a_link_is_rehearsed_on_the_cue() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    link_quickly(&mut rig.app);
    let app = &mut rig.app;
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Char('E'));
    assert!(app.nav.playground.rehearsing().is_none(), "a rehearsal ran into a cue going nowhere");
    app.nav.audio_setup.cue.set_route(CueRoute::Split);
    press(app, KeyCode::Char('E'));
    assert_eq!(app.nav.playground.rehearsing(), Some(0));
    rig.run(1.0);
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.meter.view(PlayerId::Preview).slot, Some(pg.slots[0].id));
    assert!(pg.meter.view(PlayerId::A).slot.is_none(), "a rehearsal took a deck");
    press(&mut rig.app, KeyCode::Char('E'));
    assert!(rig.app.nav.playground.rehearsing().is_none());
}

/// Half a second of silence before a beat of clicks: beat one is found
/// on the first click, and a launch plays it on the bar, not half a
/// second late. `g` moves it, and Esc puts it back.
#[test]
fn a_files_beat_one_lands_on_the_bar() {
    let dir = scratch("downbeat");
    let path = dir.join("clicks_120bpm.wav");
    let spec = hound::WavSpec { channels: 1, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut wav = hound::WavWriter::create(&path, spec).unwrap();
    let (lead, beat) = (22_050usize, 22_050usize);
    for i in 0..lead + 8 * beat {
        let into = i.checked_sub(lead).map_or(usize::MAX, |n| n % beat);
        let click = if into < 400 { ((into as f32) * 0.5).sin() * 20_000.0 } else { 0.0 };
        wav.write_sample(click as i16).unwrap();
    }
    wav.finalize().unwrap();
    let mut rig = Rig::new();
    let app = &mut rig.app;
    crate::test_mouse::space(app, 'x');
    app.add_loop_file(path.to_str().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.nav.playground.loader.is_loading(app.nav.playground.slots[0].id) && std::time::Instant::now() < deadline {
        app.follow_tempo();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.follow_tempo();
    let downbeat = app.nav.playground.slots[0].downbeat;
    assert!((downbeat - 0.5).abs() < 0.015, "beat one was found at {downbeat}");
    while app.nav.playground.quantum != Quantum::None {
        press(app, KeyCode::Char('q'));
    }
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Enter);
    rig.run(0.25);
    let first = rig.heard.iter().step_by(2).position(|s| s.abs() > 0.05).expect("nothing was heard");
    assert!(first < 1_000, "beat one sounded {first} frames after the launch");
    // g moves it by ear, and Esc puts it back.
    let app = &mut rig.app;
    press(app, KeyCode::Char('g'));
    press(app, KeyCode::Char('l'));
    press(app, KeyCode::Char('l'));
    assert!((app.nav.playground.slots[0].downbeat - downbeat - 0.01).abs() < 1e-9);
    press(app, KeyCode::Esc);
    assert_eq!(app.nav.playground.slots[0].downbeat, downbeat);
    std::fs::remove_dir_all(&dir).ok();
}

/// The set's places click as their keys, at the usual size and the
/// smallest: in link mode a circle is the link's end, a chained circle's
/// number holds its link (`t`), the REC light stops the recording (`b`).
#[test]
fn the_sets_places_click_as_their_keys() {
    use crate::test_mouse::{click, frame_at};
    use crate::ui::hit::{Spot, Target};
    for (w, h) in [(120, 40), (60, 16)] {
        let mut app = song();
        with_circles(&mut app);
        app.export_dir = Some(scratch(&format!("clicks-{w}")));
        app.nav.playground_screen.cursor = 0;
        press(&mut app, KeyCode::Char('L'));
        frame_at(&mut app, w, h);
        click(&mut app, Target::Playground(Spot::Circle(1)));
        assert!(app.nav.playground.slots[0].link.is_some(), "a click did not end the link at {w}x{h}");
        assert_eq!(app.nav.playground.on(PlayerId::A), None, "the click launched instead of linking");
        frame_at(&mut app, w, h);
        click(&mut app, Target::Playground(Spot::Link(0)));
        assert!(app.nav.playground_screen.held.is_some(), "the chain's number did not hold the link");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('b'));
        frame_at(&mut app, w, h);
        click(&mut app, Target::Playground(Spot::Rec));
        assert!(app.set_recorder.recording().is_none(), "the REC light did not stop the set");
        app.set_recorder.finish();
    }
}

/// `b` records the set, and what it records is, to the sample, what the
/// device was given from the block after `b` to the block before the
/// second.
#[test]
fn the_recorded_set_is_what_was_heard() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    let app = &mut rig.app;
    app.export_dir = Some(scratch("record"));
    // The song's synths have no notes: the setup card's tone is what the
    // device is given, after the master, as a set would be.
    app.engine.shared.mixer_command_tx.send(phosphor_core::mixer::MixerCommand::SetTestTone { on: true }).unwrap();
    rig.run(0.2);
    press(&mut rig.app, KeyCode::Char('b'));
    let target = rig.app.set_recorder.recording().expect("b recorded nothing").to_path_buf();
    let from = rig.heard.len();
    rig.run(0.5);
    let to = rig.heard.len();
    press(&mut rig.app, KeyCode::Char('b'));
    rig.run(0.1);
    rig.app.set_recorder.finish();
    let mut file = hound::WavReader::open(&target).expect("the set was not saved");
    let saved: Vec<f32> = file.samples::<f32>().map(Result::unwrap).collect();
    assert_eq!(saved.len(), to - from, "the set held other than what was heard");
    assert!(saved == rig.heard[from..to], "the set is not what was heard");
    assert!(saved.iter().any(|s| s.abs() > 1e-4), "the set is silence");
    std::fs::remove_dir_all(target.parent().unwrap()).ok();
}
