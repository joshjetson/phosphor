//! The playground's screen, driven the way the terminal drives it: its
//! keys and its clicks doing the same things, every edit undone and redone,
//! the mix and deck B taking over through the real engine, the circles
//! kept by a session, and the screen at every size.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use phosphor_app::playground::decks::Deck;
use phosphor_app::playground::screen::Focus;
use phosphor_core::cue::CueRoute;
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::playground::{PlayerId, Quantum};
use phosphor_core::mixer::{clip_snapshot_channel, Mixer};
use phosphor_core::transport::Transport;

use crate::app::App;
use crate::test_mouse::{app as two_tracks, click, frame, frame_at, mouse, space};
use crate::test_support::{press, press_ctrl, press_shift, screen, type_line};
use crate::ui::hit::{Spot, Target};

const BAR: i64 = 4 * Transport::PPQ;

/// What a step of a test presses.
type Keys<'a> = &'a dyn Fn(&mut App);

/// The two synth tracks of the mouse's tests, the second given a clip of
/// its own: two tracks, so two circles can play on two decks.
pub(crate) fn song() -> App {
    let mut app = two_tracks();
    let second = app.nav.tracks.iter().rposition(|t| t.instrument_type.is_some()).unwrap();
    app.nav.tracks[second].clips.push(crate::state::Clip::of_notes(0, BAR, Vec::new()));
    app.nav.tracks[second].order_clips();
    app
}

/// The playground up, with a circle for the first clip of each track:
/// `a`, down the add list to the row, Enter.
pub(crate) fn with_circles(app: &mut App) {
    space(app, 'x');
    assert!(app.nav.playground_screen.open, "Space X did not open the playground");
    let rows = |app: &App| app.nav.playground_screen.adding.as_ref().map(|(r, _)| r.clone()).unwrap_or_default();
    press(app, KeyCode::Char('a'));
    let first = rows(app).iter().position(|r| r.words().starts_with(&app.nav.tracks[first_synth(app)].name)).unwrap();
    for _ in 0..first {
        press(app, KeyCode::Char('j'));
    }
    press(app, KeyCode::Enter);
    press(app, KeyCode::Char('a'));
    let last = rows(app).len() - 1;
    for _ in 0..last {
        press(app, KeyCode::Char('j'));
    }
    press(app, KeyCode::Enter);
    assert_eq!(app.nav.playground.slots.len(), 2);
    frame(app);
}

fn first_synth(app: &App) -> usize {
    app.nav.tracks.iter().position(|t| t.instrument_type.is_some()).unwrap()
}

/// What the decks hold, which are cued, the crossfader and the mix: what
/// a key and a click must leave alike.
fn decks(app: &App) -> String {
    let pg = &app.nav.playground;
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:.3} {}",
        pg.on(PlayerId::A),
        pg.on(PlayerId::B),
        pg.on(PlayerId::Preview),
        pg.deck_cued(Deck::A),
        pg.deck_cued(Deck::B),
        pg.shown_crossfader(),
        pg.mix_progress(std::time::Instant::now()).is_some(),
    )
}

/// Launch, the cue, a deck's cue switch, the crossfader at both ends and
/// the mix: each click leaves the decks as its key does.
#[test]
fn a_click_does_what_its_key_does() {
    let (mut keys, mut clicks) = (song(), song());
    for app in [&mut keys, &mut clicks] {
        with_circles(app);
        app.nav.audio_setup.cue.set_route(CueRoute::Split);
    }
    let steps: [(Keys, Target); 7] = [
        (&|a| { a.nav.playground_screen.cursor = 0; press(a, KeyCode::Enter) }, Target::Playground(Spot::Circle(0))),
        (&|a| { a.nav.playground_screen.cursor = 1; press(a, KeyCode::Enter) }, Target::Playground(Spot::Circle(1))),
        (&|a| { a.nav.playground_screen.cursor = 1; press(a, KeyCode::Char('e')) }, Target::Playground(Spot::CircleCue(1))),
        (&|a| press(a, KeyCode::Char('1')), Target::Playground(Spot::DeckCue(Deck::A))),
        (&|a| press(a, KeyCode::Char('q')), Target::Playground(Spot::Quantum)),
        (&|a| press(a, KeyCode::Char(']')), Target::Playground(Spot::MixLength)),
        (&|a| press(a, KeyCode::Char('m')), Target::Playground(Spot::Mix)),
    ];
    for (n, (key, target)) in steps.iter().enumerate() {
        key(&mut keys);
        frame(&mut keys);
        click(&mut clicks, *target);
        assert_eq!(decks(&keys), decks(&clicks), "step {n}: {target:?}");
        assert_eq!(
            (keys.nav.playground.quantum, keys.nav.playground.mix_bars),
            (clicks.nav.playground.quantum, clicks.nav.playground.mix_bars),
            "step {n}"
        );
    }
    // The crossfader's ends: L, and a click at the rail's far end.
    press(&mut keys, KeyCode::Char('j'));
    press(&mut keys, KeyCode::Char('j'));
    assert_eq!(keys.nav.playground_screen.focus, Focus::Mixer);
    press_shift(&mut keys, 'L');
    let rail = clicks.mouse.hits.find(Target::Playground(Spot::Crossfader)).unwrap();
    mouse(&mut clicks, MouseEventKind::Down(MouseButton::Left), (rail.right() - 1, rail.y), KeyModifiers::NONE);
    mouse(&mut clicks, MouseEventKind::Up(MouseButton::Left), (rail.right() - 1, rail.y), KeyModifiers::NONE);
    assert_eq!(decks(&keys), decks(&clicks), "the crossfader at B");
    assert_eq!(keys.nav.playground.shown_crossfader(), 1.0);
    // h nudges it an eighth back.
    press(&mut keys, KeyCode::Char('h'));
    assert!((keys.nav.playground.shown_crossfader() - 0.875).abs() < 1e-6);
    // A drag along the rail follows the pointer.
    let mid = rail.x + rail.width / 2;
    mouse(&mut clicks, MouseEventKind::Down(MouseButton::Left), (rail.x, rail.y), KeyModifiers::NONE);
    mouse(&mut clicks, MouseEventKind::Drag(MouseButton::Left), (mid, rail.y), KeyModifiers::NONE);
    mouse(&mut clicks, MouseEventKind::Up(MouseButton::Left), (mid, rail.y), KeyModifiers::NONE);
    let x = clicks.nav.playground.shown_crossfader();
    assert!((0.3..0.7).contains(&x), "the drag left the crossfader at {x}");
    // A deck's stop, and x on its circle.
    click(&mut clicks, Target::Playground(Spot::DeckStop(Deck::A)));
    keys.nav.playground_screen.focus = Focus::Grid;
    keys.nav.playground_screen.cursor = 0;
    press(&mut keys, KeyCode::Char('x'));
    assert_eq!(keys.nav.playground.on(PlayerId::A), None);
    assert_eq!(clicks.nav.playground.on(PlayerId::A), None);
}

/// With the cue going nowhere, `e` plays nothing — never on the main
/// output — and says how to set it.
#[test]
fn the_cue_off_plays_nothing_and_says_how_to_set_it() {
    let mut app = song();
    with_circles(&mut app);
    assert_eq!(app.nav.audio_setup.cue.route(), CueRoute::Off);
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(app.nav.playground.on(PlayerId::Preview), None);
    let said = app.live_status().unwrap_or_default().to_string();
    assert!(said.contains("spc g"), "{said}");
    assert!(said.chars().count() <= 60, "{said}");
}

/// Everything that makes or changes a circle is one `u`, and Ctrl+R puts
/// it back: add, name, once, paste, a tempo halved, the quantum, the mix
/// length, delete.
#[test]
fn every_edit_undoes_and_redoes() {
    let mut app = song();
    let snapshot = |app: &App| format!("{:?}", app.nav.playground.circles());
    space(&mut app, 'x');
    let mut seen = vec![snapshot(&app)];
    let edits: [Keys; 8] = [
        &|a| {
            press(a, KeyCode::Char('a'));
            press(a, KeyCode::Char('j'));
            press(a, KeyCode::Enter);
        },
        &|a| {
            press(a, KeyCode::Char('n'));
            for _ in 0..12 {
                press(a, KeyCode::Backspace);
            }
            type_line(a, "drop");
            press(a, KeyCode::Enter);
        },
        &|a| press(a, KeyCode::Char('o')),
        &|a| {
            press(a, KeyCode::Char('y'));
            press(a, KeyCode::Char('p'));
        },
        &|a| press(a, KeyCode::Char('q')),
        &|a| press(a, KeyCode::Char('[')),
        &|a| press(a, KeyCode::Char('Q')),
        &|a| {
            press(a, KeyCode::Char('d'));
            press(a, KeyCode::Char('y'));
        },
    ];
    for edit in edits {
        edit(&mut app);
        let now = snapshot(&app);
        assert_ne!(seen.last(), Some(&now), "an edit changed nothing: {now}");
        seen.push(now);
    }
    assert_eq!(app.nav.playground.slots[0].name, "drop");
    for want in seen.iter().rev().skip(1) {
        press(&mut app, KeyCode::Char('u'));
        assert_eq!(&snapshot(&app), want, "undo did not go back one edit");
    }
    for want in seen.iter().skip(1) {
        press_ctrl(&mut app, 'r');
        assert_eq!(&snapshot(&app), want, "redo did not come forward one edit");
    }
}

/// The circles go into the song and come back out of it.
#[test]
fn a_session_keeps_its_circles() {
    let mut app = song();
    with_circles(&mut app);
    press(&mut app, KeyCode::Char('o'));
    press(&mut app, KeyCode::Char(']'));
    let dir = std::env::temp_dir().join(format!("phosphor-playground-session-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("set.phos");
    assert!(app.do_save(path.to_str().unwrap()));
    let mut back = App::new(phosphor_core::EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    back.do_load(path.to_str().unwrap());
    let names = |app: &App| app.nav.playground.slots.iter().map(|s| (s.name.clone(), s.once)).collect::<Vec<_>>();
    assert_eq!(names(&back), names(&app));
    assert_eq!(back.nav.playground.mix_bars, 16);
    assert!(back.nav.playground.slots.iter().enumerate().all(|(i, _)| {
        let song = phosphor_app::playground::Song { tracks: &back.nav.tracks, tempo: &back.nav.tempo };
        !back.nav.playground.is_missing(i, song)
    }), "a track circle lost its track across the save");
    std::fs::remove_dir_all(&dir).ok();
}

/// The screen draws at the smallest size and a large one, with no
/// circles, a few, and more than fit — scrolled to the cursor.
#[test]
fn the_screen_draws_at_every_size() {
    let mut app = song();
    space(&mut app, 'x');
    for (w, h) in [(60, 16), (120, 40), (61, 17), (200, 60)] {
        frame_at(&mut app, w, h);
        let text = screen(&app, w, h);
        assert!(text.contains("-- PLAYGROUND --"), "{w}x{h}:\n{text}");
        assert!(text.contains("a adds"), "the add circle is missing at {w}x{h}:\n{text}");
        assert!(text.contains("mix 8 bars"), "{w}x{h}:\n{text}");
    }
    with_circles_again(&mut app, 40);
    for (w, h) in [(60, 16), (120, 40)] {
        app.nav.playground_screen.cursor = 39;
        frame_at(&mut app, w, h);
        let text = screen(&app, w, h);
        let name = &app.nav.playground.slots[39].name;
        assert!(text.contains(&name[..name.len().min(4)]), "the cursor's circle is off the screen at {w}x{h}:\n{text}");
        assert!(app.mouse.hits.find(Target::Playground(Spot::Circle(39))).is_some());
    }
}

/// `count` circles, pasted from the first clip's.
fn with_circles_again(app: &mut App, count: usize) {
    press(app, KeyCode::Char('a'));
    press(app, KeyCode::Char('j'));
    press(app, KeyCode::Enter);
    press(app, KeyCode::Char('y'));
    while app.nav.playground.slots.len() < count {
        press(app, KeyCode::Char('p'));
    }
}

/// A click on a circle's name picks it without launching it; a circle
/// deleted while it plays stops at once, and its undo brings it back
/// stopped; a deck's cue switch is refused, as `e` is, with the cue off;
/// and a screen too small for every circle says how many are hidden.
#[test]
fn a_name_picks_a_deleted_circle_stops_and_the_hidden_are_counted() {
    let mut app = song();
    with_circles(&mut app);
    click(&mut app, Target::Playground(Spot::Name(0)));
    assert_eq!(app.nav.playground_screen.cursor, 0);
    assert_eq!(app.nav.playground.on(PlayerId::A), None, "a click on the name launched it");
    press(&mut app, KeyCode::Enter);
    let id = app.nav.playground.slots[0].id;
    assert_eq!(app.nav.playground.on(PlayerId::A), Some(id));
    press(&mut app, KeyCode::Char('d'));
    // The cursor walks away before the answer: the circle asked about goes.
    app.nav.playground_screen.cursor = 1;
    press(&mut app, KeyCode::Char('y'));
    assert!(app.nav.playground.index_of(id).is_none(), "the wrong circle was deleted");
    assert_eq!(app.nav.playground.on(PlayerId::A), None, "the deck played on under a deleted circle");
    press(&mut app, KeyCode::Char('u'));
    assert!(app.nav.playground.index_of(id).is_some());
    assert_eq!(app.nav.playground.on(PlayerId::A), None, "undo launched the circle again");

    press(&mut app, KeyCode::Char('1'));
    assert!(!app.nav.playground.deck_cued(Deck::A), "a deck went into a cue that goes nowhere");
    assert!(app.live_status().unwrap_or_default().contains("spc g"));

    with_circles_again(&mut app, 30);
    app.nav.playground_screen.cursor = 0;
    frame_at(&mut app, 60, 16);
    let text = screen(&app, 60, 16);
    assert!(text.contains("\u{2193}") && text.contains("more"), "the hidden circles were not counted:\n{text}");
    app.nav.playground_screen.cursor = 29;
    frame_at(&mut app, 60, 16);
    assert!(screen(&app, 60, 16).contains("\u{2191}"), "the circles above were not counted");
}

/// Esc backs out a step at a time, and the song's keys are the song's
/// again: Space X closes as it opened, and the decks play on.
#[test]
fn esc_backs_out_and_the_decks_play_on() {
    let mut app = song();
    with_circles(&mut app);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('a'));
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.playground_screen.adding.is_none());
    press(&mut app, KeyCode::Char('j'));
    press(&mut app, KeyCode::Char('j'));
    assert_eq!(app.nav.playground_screen.focus, Focus::Mixer);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.playground_screen.focus, Focus::Grid);
    press(&mut app, KeyCode::Esc);
    assert!(!app.nav.playground_screen.open);
    assert!(app.nav.playground.on(PlayerId::A).is_some(), "leaving the screen stopped the deck");
    assert!(app.live_status().unwrap_or_default().contains("spc x"));
    space(&mut app, 'x');
    assert!(app.nav.playground_screen.open);
    space(&mut app, 'x');
    assert!(!app.nav.playground_screen.open);
    // Space 2 from the playground goes to the tracks.
    space(&mut app, 'x');
    space(&mut app, '2');
    assert!(!app.nav.playground_screen.open);
}

// ── Through the engine ──

/// The app and a mixer playing what it sends, the playground's meter
/// shared, as the audio thread and the screen share it.
pub(crate) struct Rig {
    pub(crate) app: App,
    mixer: Mixer,
    transport: Arc<Transport>,
    _clips: crossbeam_channel::Receiver<phosphor_core::clip::ClipSnapshot>,
    /// Everything the device was given, interleaved.
    pub(crate) heard: Vec<f32>,
}

impl Rig {
    pub(crate) fn new() -> Self {
        let app = song();
        let rx = app.mixer_rx.clone().expect("a headless app keeps the command receiver");
        let (clip_tx, clips) = clip_snapshot_channel();
        let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 44_100, 64);
        mixer.set_playground_meter(Arc::clone(&app.nav.playground.meter));
        let transport = app.engine.transport.clone();
        Self { app, mixer, transport, _clips: clips, heard: Vec::new() }
    }

    /// `seconds` of audio, a frame of the screen every 16 blocks.
    pub(crate) fn run(&mut self, seconds: f64) {
        let mut out = vec![0.0f32; 64 * 2];
        let blocks = (seconds * 44_100.0 / 64.0) as usize;
        for n in 0..blocks {
            self.mixer.process(&mut out, &[], &self.transport);
            self.heard.extend_from_slice(&out);
            if n % 16 == 0 {
                self.app.follow_tempo();
                self.app.tick_playground();
            }
        }
    }
}

/// A circle played once ends; deck B, playing, becomes A — the fader
/// brought to it — and the next launch is the new B.
#[test]
fn when_a_ends_b_becomes_a_through_the_engine() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    let app = &mut rig.app;
    press(app, KeyCode::Char('q')); // launches start at once
    while app.nav.playground.quantum != Quantum::None {
        press(app, KeyCode::Char('q'));
    }
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Char('o')); // the first plays once: a bar
    press(app, KeyCode::Enter);
    app.nav.playground_screen.cursor = 1;
    press(app, KeyCode::Enter);
    let (first, second) = (app.nav.playground.slots[0].id, app.nav.playground.slots[1].id);
    rig.run(0.5);
    assert_eq!(rig.app.nav.playground.meter.view(PlayerId::A).slot, Some(first));
    assert_eq!(rig.app.nav.playground.meter.view(PlayerId::B).slot, Some(second));
    rig.run(2.5);
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.player_of(Deck::A), PlayerId::B, "B did not become A when A ended");
    assert_eq!(pg.shown_crossfader(), 0.0);
    assert!(pg.meter.view(PlayerId::B).slot == Some(second), "the deck playing on was cut");
}

/// The automatic mix carries the crossfader from A to B over the mix's
/// bars once B is heard, then stops A, and B becomes A.
#[test]
fn the_mix_carries_a_into_b_through_the_engine() {
    let mut rig = Rig::new();
    with_circles(&mut rig.app);
    let app = &mut rig.app;
    while app.nav.playground.quantum != Quantum::None {
        press(app, KeyCode::Char('q'));
    }
    while app.nav.playground.mix_bars != 1 {
        press(app, KeyCode::Char('['));
    }
    app.nav.playground_screen.cursor = 0;
    press(app, KeyCode::Enter);
    app.nav.playground_screen.cursor = 1;
    press(app, KeyCode::Enter);
    press(app, KeyCode::Char('m'));
    assert!(app.nav.playground.mix_progress(std::time::Instant::now()).is_some());
    let second = app.nav.playground.slots[1].id;
    // A bar at 120 is two seconds; the screen's clock is the wall's.
    let began = std::time::Instant::now();
    let mut halfway = None;
    while began.elapsed().as_secs_f64() < 4.0 && rig.app.nav.playground.mix_progress(std::time::Instant::now()).is_some() {
        rig.run(0.05);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let x = rig.app.nav.playground.shown_crossfader();
        if (0.2..0.8).contains(&x) {
            halfway = Some(x);
        }
    }
    assert!(halfway.is_some(), "the fader jumped rather than moved");
    rig.run(0.5);
    let pg = &rig.app.nav.playground;
    assert_eq!(pg.player_of(Deck::A), PlayerId::B, "B did not become A after the mix");
    assert_eq!(pg.on(PlayerId::B), Some(second));
    assert_eq!(pg.on(PlayerId::A), None, "the deck mixed out of is still on");
}
