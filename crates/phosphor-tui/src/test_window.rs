//! The seam a window plugs into (`window::Host`), driven through the real
//! run: a window's close is the quit key, the system ending the session
//! keeps the song as a version, as a terminal hanging up does — and the
//! screen is drawn only when something on it can have changed, with time
//! made up by the scripted window rather than read off the clock.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::Event;
use phosphor_app::versions;
use phosphor_core::project::TrackHandle;
use phosphor_core::EngineConfig;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

use crate::app::App;
use crate::state::{ConfirmKind, InstrumentType};
use crate::window::Host;

thread_local! {
    /// Frames the scripted window has been asked for events.
    static FRAMES: Cell<u32> = const { Cell::new(0) };
    /// The frame the close button is pressed on, and the one the session
    /// ends on.
    static CLOSE_AT: Cell<u32> = const { Cell::new(u32::MAX) };
    static END_AT: Cell<u32> = const { Cell::new(u32::MAX) };
    /// The window's made-up time: where it started, and how far it has
    /// gone — each wait the loop asks for passes at once.
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    static GONE: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// The session ends once this much made-up time has gone.
    static END_AFTER: Cell<Duration> = const { Cell::new(Duration::MAX) };
    /// Every wait the loop asked for, with the time it was asked at.
    static WAITS: RefCell<Vec<(Duration, Duration)>> = const { RefCell::new(Vec::new()) };
    /// Events handed over once their time has come.
    static SCRIPT: RefCell<Vec<(Duration, Event)>> = const { RefCell::new(Vec::new()) };
    /// A strip whose level falls through each wait, as the audio thread's
    /// meters fall through silence.
    static FALLING: RefCell<Option<Arc<TrackHandle>>> = const { RefCell::new(None) };
}

fn now() -> Instant {
    START.with(|s| s.get().unwrap_or_else(Instant::now)) + GONE.with(Cell::get)
}

/// A window with no keys but the script's, whose close and session end
/// come on cue, and whose time passes only as the loop waits.
impl Host for TestBackend {
    fn next_event(&mut self, wait: Duration) -> io::Result<Option<Event>> {
        FRAMES.with(|f| f.set(f.get() + 1));
        let gone = GONE.with(Cell::get);
        WAITS.with(|w| w.borrow_mut().push((gone, wait)));
        if let Some(event) = SCRIPT.with(|s| {
            let mut script = s.borrow_mut();
            let due = script.first().is_some_and(|(at, _)| *at <= gone + wait);
            due.then(|| script.remove(0))
        }) {
            GONE.with(|g| g.set(g.get().max(event.0)));
            return Ok(Some(event.1));
        }
        GONE.with(|g| g.set(gone + wait));
        FALLING.with(|f| {
            if let Some(handle) = f.borrow().as_ref() {
                let frames = (wait.as_secs_f32() * 48_000.0) as usize;
                handle.vu.publish(0.0, 0.0, phosphor_core::engine::vu_release(frames, 48_000.0));
            }
        });
        Ok(None)
    }

    fn now(&self) -> Instant {
        now()
    }

    fn close_asked(&mut self) -> bool {
        FRAMES.with(Cell::get) == CLOSE_AT.with(Cell::get)
    }

    fn session_ending(&mut self) -> bool {
        FRAMES.with(Cell::get) >= END_AT.with(Cell::get) || GONE.with(Cell::get) >= END_AFTER.with(Cell::get)
    }
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-tui-window-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn new_app() -> App {
    App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false)
}

/// A saved song with one change since, keeping versions under `dir`.
fn changed_song(dir: &Path) -> (App, PathBuf) {
    let mut app = new_app();
    app.versions.turn_on(Some(dir.join("autosave")));
    let song = dir.join("neon.phos");
    assert!(app.do_save(&song.display().to_string()));
    app.create_instrument_track_undoable(InstrumentType::Synth);
    (app, song)
}

/// Start the scripted window afresh: no events, no falling meter.
fn reset(close_at: u32, end_at: u32, end_after: Duration) {
    FRAMES.with(|f| f.set(0));
    CLOSE_AT.with(|c| c.set(close_at));
    END_AT.with(|e| e.set(end_at));
    START.with(|s| s.set(Some(Instant::now())));
    GONE.with(|g| g.set(Duration::ZERO));
    END_AFTER.with(|e| e.set(end_after));
    WAITS.with(|w| w.borrow_mut().clear());
    SCRIPT.with(|s| s.borrow_mut().clear());
    FALLING.with(|f| *f.borrow_mut() = None);
}

fn run_terminal(app: &mut App) {
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    app.run_on(&mut terminal).unwrap();
}

fn run(app: &mut App, close_at: u32, end_at: u32) {
    reset(close_at, end_at, Duration::MAX);
    run_terminal(app);
}

/// Run `app` for `span` of made-up time, with `script` handed over on cue;
/// answers the frames drawn.
fn run_for(app: &mut App, span: Duration, script: Vec<(Duration, Event)>) -> u64 {
    reset(u32::MAX, u32::MAX, span);
    SCRIPT.with(|s| *s.borrow_mut() = script);
    // No message left from the start-up on the bottom bar.
    app.status_message = None;
    let before = app.redraw.pace.drawn;
    run_terminal(app);
    app.redraw.pace.drawn - before
}

/// The made-up times the loop asked for a frame's wait — the screen
/// moving — between `from` and `to`.
fn fast_waits(from: Duration, to: Duration) -> usize {
    WAITS.with(|w| w.borrow().iter().filter(|(at, wait)| *at >= from && *at < to && *wait <= Duration::from_millis(16)).count())
}

/// Closing the window with unsaved changes asks, as `q` does, and the
/// window stays: the run goes on past the press.
#[test]
fn closing_the_window_asks_about_unsaved_changes() {
    let dir = folder("close");
    let (mut app, _) = changed_song(&dir);
    run(&mut app, 1, 4);
    assert!(app.nav.confirm_modal.open, "the close quit without asking");
    assert_eq!(app.nav.confirm_modal.kind, ConfirmKind::QuitOverChanges);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A logout or a shutdown under the window ends the run at once, and the
/// changes are kept as a saved version on the way out.
#[test]
fn the_session_ending_keeps_the_changes() {
    let dir = folder("ending");
    let (mut app, song) = changed_song(&dir);
    run(&mut app, u32::MAX, 2);
    assert!(app.hangup.raised());
    let kept = versions::list(&versions::folder_of(&song));
    assert_eq!(kept.len(), 1, "the song's changes were not kept");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A song sitting still draws the opening frames, then about one frame a
/// second, and the loop waits long between passes instead of a frame's
/// time.
#[test]
fn a_still_song_rests() {
    let mut app = new_app();
    let frames = run_for(&mut app, Duration::from_secs(30), Vec::new());
    // The opening two seconds at the full rate, then one a second.
    assert!(frames < 125 + 30 + 20, "thirty still seconds drew {frames} frames");
    let passes = FRAMES.with(Cell::get);
    assert!(passes < 30 * 10 + 100, "thirty still seconds took {passes} passes");
    assert_eq!(fast_waits(Duration::from_secs(5), Duration::from_secs(30)), 0, "the loop kept a frame's pace at rest");
}

/// A key at rest is answered with frames at once; the screen rests again
/// once the heat is spent.
#[test]
fn an_event_at_rest_draws_at_once() {
    let mut app = new_app();
    let at = Duration::from_secs(10);
    let frames = run_for(&mut app, Duration::from_secs(20), vec![(at, Event::Resize(120, 40))]);
    // Two seconds at the full rate after the start and after the event,
    // one a second otherwise.
    assert!(frames < 2 * 125 + 20 + 20, "{frames} frames");
    let after = fast_waits(at, at + Duration::from_millis(500));
    assert!(after >= 20, "the event was not answered at the full rate: {after} fast passes");
    assert_eq!(fast_waits(at + Duration::from_secs(3), Duration::from_secs(20)), 0, "the screen never rested again");
}

/// Playing draws every frame, as every frame was drawn before.
#[test]
fn playing_draws_every_frame() {
    let mut app = new_app();
    app.engine.transport.play();
    let span = Duration::from_secs(5);
    let frames = run_for(&mut app, span, Vec::new());
    let every = (span.as_millis() / 16) as u64;
    assert!(frames + 2 >= every, "five seconds of playing drew {frames} frames, not {every}");
    app.engine.transport.stop();
}

/// An armed audio track's input can light its meter with nothing
/// pressed: the loop keeps a frame's pace watching it, and still draws
/// only the safety frame while the input is quiet.
#[test]
fn an_armed_input_is_watched_at_a_frames_pace() {
    let mut app = new_app();
    app.create_audio_track();
    let audio = app.nav.tracks.iter_mut().find(|t| t.kind == phosphor_core::project::TrackKind::Audio).expect("an audio track");
    audio.armed = true;
    let frames = run_for(&mut app, Duration::from_secs(20), Vec::new());
    let slow = WAITS.with(|w| {
        w.borrow().iter().filter(|(at, wait)| *at >= Duration::from_secs(5) && *wait > Duration::from_millis(16)).count()
    });
    assert_eq!(slow, 0, "the loop rested {slow} times past a frame's wait with an input armed");
    assert!(frames < 125 + 20 + 20, "a quiet armed input drew {frames} frames in 20 s");
}

/// A version due on the clock is seen on its moment, not at the end of a
/// rest's wait.
#[test]
fn a_timer_wakes_the_loop_on_its_moment() {
    let dir = folder("timer");
    let (mut app, _) = changed_song(&dir);
    reset(u32::MAX, u32::MAX, Duration::from_secs(12));
    // Due at a moment between two of a rest's waits, in made-up time: the
    // clock started at the save, a little before the window's.
    let edit = app.nav.undo_stack.edit_id();
    let since = app.versions.next_due(edit).expect("a version due") - app.versions.interval;
    let at = Duration::from_millis(7_109);
    app.versions.interval = (START.with(Cell::get).unwrap() + at).duration_since(since);
    app.status_message = None;
    run_terminal(&mut app);
    let woke = WAITS.with(|w| w.borrow().iter().any(|(pass, _)| *pass >= at && *pass <= at + Duration::from_millis(2)));
    assert!(woke, "no pass on the version's moment ({at:?} in)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// After a sound, the meters fall at the full rate until they show
/// nothing, and then the screen rests and stays at rest.
#[test]
fn the_meters_fall_to_nothing_then_the_screen_rests() {
    let mut app = new_app();
    let handle = app.nav.tracks.iter().find_map(|t| t.handle.clone()).expect("a strip with a meter");
    handle.vu.set(0.9, 0.9);
    let span = Duration::from_secs(120);
    reset(u32::MAX, u32::MAX, span);
    FALLING.with(|f| *f.borrow_mut() = Some(handle.clone()));
    app.status_message = None;
    run_terminal(&mut app);
    let waits = WAITS.with(|w| w.borrow().clone());
    let last_fast = waits.iter().rposition(|(_, wait)| *wait <= Duration::from_millis(16)).expect("no frames for the fall");
    let rested_at = waits[last_fast].0;
    // 0.9 falls at 20 dB a second to −60 dB in about three seconds, and
    // the heat after it is little more than a second.
    assert!(rested_at >= Duration::from_secs(2), "rested at {rested_at:?}, before the meter fell");
    assert!(rested_at < Duration::from_secs(100), "never rested: the last fast pass was at {rested_at:?}");
    let (l, _) = handle.vu.get();
    assert!(l < phosphor_app::state::meter_hold::QUIET, "the meter still shows {l}");
    let fast = waits[..last_fast].iter().filter(|(_, wait)| *wait <= Duration::from_millis(16)).count();
    assert!(fast >= 100, "the fall was drawn with {fast} frames, not smoothly");
}
