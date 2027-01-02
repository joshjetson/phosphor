//! What a window's glow is told, and the motion it lights: the control
//! the player is on marked brighter, the theme's ground named, the sparks
//! as embers with trails, and the envelope's dot following a key played
//! live. The terminal is told none of it.

use crossterm::event::KeyCode;
use phosphor_app::motion::Level;

use crate::app::App;
use crate::pixels::tests::{sink_untouched, Window};
use crate::pixels::{Shape, FOCUS, HELD, MOVING, PANEL};
use crate::state::*;
use crate::test_pixels_faces::tests::{face, playing_roll};
use crate::test_pixels_scenes::tests::{draw, drawn_in_a_window, mixer};
use crate::test_support::press;

/// The face's selected knob, in a window, is marked for the brighter glow,
/// at the knob's own cells; the terminal is told nothing.
#[test]
fn the_knob_being_turned_is_lit() {
    let _ = draw(&mut face(InstrumentType::Juno60, 5), 140, 42);
    assert!(sink_untouched(), "the terminal kept a light");
    let _window = Window::open();
    let (_, o) = drawn_in_a_window(&mut face(InstrumentType::Juno60, 5), 140, 42);
    let lit: Vec<_> = o.lit.iter().filter(|l| l.strength == FOCUS).collect();
    assert_eq!(lit.len(), 1, "one knob under the cursor: {:?}", o.lit);
    // Moving to the next knob moves the light with it.
    let mut app = face(InstrumentType::Juno60, 5);
    press(&mut app, KeyCode::Char('j'));
    let (_, moved) = drawn_in_a_window(&mut app, 140, 42);
    let next = moved.lit.iter().find(|l| l.strength == FOCUS).expect("still lit");
    assert!(next.area.x > lit[0].area.x, "{next:?} after {:?}", lit[0]);
}

/// A mixer knob held for turning glows brighter than one only selected.
#[test]
fn a_held_mixer_knob_is_lit_brighter() {
    let _window = Window::open();
    let mut app = mixer();
    let (_, o) = drawn_in_a_window(&mut app, 140, 42);
    assert!(o.lit.iter().any(|l| l.strength == FOCUS), "{:?}", o.lit);
    app.nav.mixer.held = true;
    let (_, o) = drawn_in_a_window(&mut app, 140, 42);
    assert!(o.lit.iter().any(|l| l.strength == HELD), "{:?}", o.lit);
}

/// The playhead's column is lit while the roll plays.
#[test]
fn the_playhead_is_lit() {
    let _window = Window::open();
    let (_, o) = drawn_in_a_window(&mut playing_roll(12), 140, 42);
    assert!(o.lit.iter().any(|l| l.strength == MOVING && l.area.w == 1), "{:?}", o.lit);
}

/// Every frame names the theme's ground, and whether it is a light one.
#[test]
fn the_ground_is_named_for_the_theme() {
    let _window = Window::open();
    let (_, dark) = drawn_in_a_window(&mut face(InstrumentType::Synth, 0), 60, 16);
    let dark = dark.ground.expect("a ground");
    assert!(!dark.light);
    assert_eq!(dark.colour, crate::theme::bg_val());
    crate::theme::set_theme(15);
    let (_, paper) = drawn_in_a_window(&mut face(InstrumentType::Synth, 0), 60, 16);
    crate::theme::set_theme(0);
    assert!(paper.ground.expect("a ground").light, "Paper is a light ground");
}

/// A spark is an ember — a round light and a core — with a trail behind
/// it thinning toward its end.
#[test]
fn sparks_are_embers_with_trails() {
    let _window = Window::open();
    let (_, o) = drawn_in_a_window(&mut playing_roll(8), 140, 42);
    let embers = o.shapes.iter().filter(|s| matches!(s, Shape::Dot { size, .. } if *size == 5.0)).count();
    assert!(embers > 0, "no embers");
    let widths: Vec<f32> = o.shapes.iter().filter_map(|s| if let Shape::Line { width, at, .. } = s { (at[0] != at[2] && at[1] != at[3]).then_some(*width) } else { None }).collect();
    assert!(widths.iter().any(|w| *w > 3.0) && widths.iter().any(|w| *w < 2.0), "a trail thins: {widths:?}");
}

/// The milestone's own screens for the window's screenshots, beside the
/// faces' and screens' dumps: a knob being turned, the Space menu over a
/// face, the mixer with a control held, and the main screens in the
/// themes the glow is tuned for (three dark, one light). `PHOS_PIXELS_DUMP`
/// is the folder; run by hand with `--ignored`.
#[test]
#[ignore]
fn dump_the_glow_screens_for_the_window() {
    use crate::test_pixels_scenes::tests::{roll, save, timeline};
    let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
    let _window = Window::open();
    let turned = || {
        let mut app = face(InstrumentType::Juno60, 3);
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        app
    };
    let menu_face = || {
        let mut app = face(InstrumentType::Juno60, 5);
        press(&mut app, KeyCode::Char(' '));
        app
    };
    let held = || {
        let mut app = mixer();
        app.nav.mixer.held = true;
        app
    };
    let scenes: [(&str, &dyn Fn() -> App); 8] = [
        ("knob-turned", &turned),
        ("menu-over-face", &menu_face),
        ("mixer-held", &held),
        ("main", &timeline),
        ("roll", &roll),
        ("mixer", &mixer),
        ("face-juno60-5", &|| face(InstrumentType::Juno60, 5)),
        ("roll-playing", &|| playing_roll(10)),
    ];
    for (theme, tag) in [(0, ""), (2, "-gruvbox"), (10, "-synthwave"), (14, "-scope"), (15, "-paper")] {
        crate::theme::set_theme(theme);
        for (name, scene) in &scenes {
            let sizes: &[(u16, u16)] = if theme == 0 { &[(140, 42), (60, 16)] } else { &[(140, 42)] };
            for &(w, h) in sizes {
                let (cells, pictures) = drawn_in_a_window(&mut scene(), w, h);
                save(&dir, &format!("{name}-{w}x{h}{tag}"), &cells, &pictures);
            }
        }
    }
    crate::theme::set_theme(0);
}

/// The transport stopped, playing and recording.
fn transport(state: &str) -> App {
    let app = playing_roll(10);
    match state {
        "stopped" => app.engine.transport.stop(),
        "recording" => app.engine.transport.toggle_record(),
        _ => {}
    }
    app
}

/// The transport glows in a window: the whole bar a panel's worth, and
/// while the song plays the play state, the position and the beat being
/// played hot; the terminal's cells are the same either way.
#[test]
fn the_transport_glows_hottest_while_playing() {
    let hot = |state: &str| {
        let _window = Window::open();
        let (cells, o) = drawn_in_a_window(&mut transport(state), 140, 42);
        let hot = o.lit.iter().filter(|l| l.strength > PANEL && l.area.y <= 1).count();
        (cells, o.lit.iter().any(|l| l.strength == PANEL && l.area.y == 0), hot, o)
    };
    let (_, panel, still, _) = hot("stopped");
    assert!(panel, "the bar is not lit");
    assert_eq!(still, 0, "nothing hot while stopped");
    let (cells, _, playing, o) = hot("playing");
    assert!(playing >= 3, "the state, the position and the beat: {playing}");
    assert!(o.shapes.iter().any(|s| matches!(s, Shape::Dot { size, .. } if *size == 2.4)), "the position as lamps");
    let terminal = draw(&mut transport("playing"), 140, 42);
    assert!(sink_untouched(), "the terminal kept a light");
    assert!(terminal == cells, "a window's transport cells differ from the terminal's");
    let (_, _, recording, _) = hot("recording");
    assert!(recording >= 3, "{recording}");
}

/// The transport's screens for the window's screenshots: stopped, playing
/// and recording at both sizes. `PHOS_PIXELS_DUMP` is the folder; run by
/// hand with `--ignored`.
#[test]
#[ignore]
fn dump_the_transport_for_the_window() {
    use crate::test_pixels_scenes::tests::save;
    let Ok(dir) = std::env::var("PHOS_PIXELS_DUMP") else { return };
    let _window = Window::open();
    for state in ["stopped", "playing", "recording"] {
        for (w, h) in [(140, 42), (60, 16)] {
            let (cells, pictures) = drawn_in_a_window(&mut transport(state), w, h);
            save(&dir, &format!("transport-{state}-{w}x{h}"), &cells, &pictures);
        }
    }
}

/// A key played into the track, with the song stopped, is the note the
/// envelope follows: held, then let go.
#[test]
fn the_envelope_follows_a_key_played_live() {
    let mut app = face(InstrumentType::Juno60, 5);
    app.nav.motion.level = Level::Full;
    let follow = |app: &mut App, now: u64| {
        let snap = app.engine.transport.snapshot();
        let mut motion = std::mem::take(&mut app.nav.motion);
        motion.follow(&app.nav, &snap, now, 0);
        app.nav.motion = motion;
    };
    let track = app.nav.track_cursor;
    follow(&mut app, 10_000);
    assert!(app.nav.motion.sounding.struck_on(track).is_none(), "nothing played yet");
    app.nav.live_keys.set(60, true);
    follow(&mut app, 10_000);
    follow(&mut app, 10_250);
    let held = app.nav.motion.sounding.struck_on(track).expect("the key is followed");
    assert!((held.since - 0.25).abs() < 1e-9 && held.held.is_none(), "{held:?}");
    app.nav.live_keys.set(60, false);
    follow(&mut app, 10_500);
    follow(&mut app, 10_600);
    let let_go = app.nav.motion.sounding.struck_on(track).expect("still followed through its release");
    assert!((let_go.held.unwrap() - 0.5).abs() < 1e-9, "{let_go:?}");
    // The terminal and the window draw the dot alike: on the envelope.
    let marked = |app: &mut App| draw(app, 140, 42).content.iter().filter(|c| c.symbol() == "\u{25CF}").count();
    app.nav.live_keys.set(62, true);
    follow(&mut app, 11_000);
    let lit = marked(&mut app);
    app.nav.motion.level = Level::Off;
    assert!(marked(&mut app) < lit, "the live note is not marked on the envelope");
}
