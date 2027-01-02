//! Where the screen is drawn and where its keys come from.
//!
//! The terminal is the screen Phosphor is made for. An optional window
//! (the `phosphor-gui` crate, behind the `gui` feature) can draw the very
//! same screen instead: the same app, the same drawing and the same keys,
//! not a second interface. This is the seam it plugs into. A [`Host`] is a
//! ratatui backend that also hands over the events the terminal would
//! have sent, as the terminal's own crossterm events, so the app cannot
//! tell which one it is talking to.
//!
//! The terminal's host is crossterm itself, and its answers are exactly
//! the ones the loop used to ask crossterm for directly.

use std::io;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event};
use phosphor_core::AudioRequest;
use ratatui::backend::{Backend, CrosstermBackend};

/// A screen the app can run on: a ratatui backend plus its input.
pub trait Host: Backend {
    /// The next event, waiting up to `wait` for one; `None` when none came.
    /// At rest the loop asks with a long wait, so a window answers its
    /// system meanwhile and comes back as soon as it has an event.
    fn next_event(&mut self, wait: Duration) -> io::Result<Option<Event>>;

    /// The time the loop paces its frames by. The clock, but for a test's
    /// screen, which makes its time up.
    fn now(&self) -> Instant {
        Instant::now()
    }

    /// Let `time` go by during the splash. A window keeps answering its
    /// system meanwhile, and keeps what was typed for the app.
    fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }

    /// Whether the computer's accessibility settings ask for less motion
    /// on screen (a Mac's "Reduce motion").
    fn reduce_motion(&self) -> bool {
        false
    }

    /// Whether the player asked to close the window since the last frame.
    /// The app answers it the way it answers its own quit key.
    fn close_asked(&mut self) -> bool {
        false
    }

    /// Whether the system is ending the session — a logout, a restart, a
    /// shutdown — and will not wait on a question. The app keeps the
    /// song's changes as a saved version and leaves, as it does when its
    /// terminal hangs up.
    fn session_ending(&mut self) -> bool {
        false
    }

    /// Once a frame: the song's name and whether it has unsaved changes,
    /// for a window's title bar.
    fn song_shown(&mut self, _name: Option<&str>, _changed: bool) {}

    /// Something the window did on its own that the bottom bar should say.
    fn take_notice(&mut self) -> Option<String> {
        None
    }
}

impl Host for CrosstermBackend<crate::console::Screen> {
    fn next_event(&mut self, wait: Duration) -> io::Result<Option<Event>> {
        if event::poll(wait)? {
            event::read().map(Some)
        } else {
            Ok(None)
        }
    }
}

/// Whether the app wants the mouse reported (Space M, `--no-mouse`). A
/// window drops the mouse's events while it does not, as a terminal does.
pub fn wants_mouse() -> bool {
    crate::console::mouse_on()
}

/// Whether the app wants keys reported coming back up, and the window's
/// focus changes: only while the computer keyboard plays. Otherwise a held
/// key arrives as presses, the way a terminal sends it.
pub fn wants_key_releases() -> bool {
    crate::console::releases_on()
}

/// The computer asks for less motion, as the window found when it opened.
static REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the computer asked for less motion ([`Host::reduce_motion`]):
/// the window's motion then starts off, until the player chooses there.
pub(crate) fn reduce_motion() -> bool {
    REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Run the app on `host` instead of the terminal — the same start-up and
/// the same way out as [`crate::run`].
pub fn run_in<H: Host>(host: H, request: AudioRequest, enable_audio: bool, enable_midi: bool, enable_mouse: bool) -> Result<()> {
    crate::console::into_window();
    REDUCE_MOTION.store(host.reduce_motion(), std::sync::atomic::Ordering::Relaxed);
    // Waveforms, the roll, meters and knobs in full resolution (`pixels`).
    crate::pixels::switch_on();
    let hangup = crate::prepare();
    let _console = crate::console::take();
    let mut terminal = ratatui::Terminal::new(host)?;
    crate::splash::show_splash(&mut terminal)?;
    let app = crate::app::App::new(request, enable_audio, enable_midi);
    let mut app = crate::start(app, hangup, enable_mouse);
    let result = app.run_on(&mut terminal);
    app.hangup.finished();
    result
}
