//! The seam a window plugs into (`window::Host`), driven through the real
//! run: a window's close is the quit key, and the system ending the
//! session keeps the song as a version, as a terminal hanging up does.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crossterm::event::Event;
use phosphor_app::versions;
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
}

/// A window with no keys, whose close and session end come on cue.
impl Host for TestBackend {
    fn next_event(&mut self, _wait: Duration) -> io::Result<Option<Event>> {
        FRAMES.with(|f| f.set(f.get() + 1));
        Ok(None)
    }

    fn close_asked(&mut self) -> bool {
        FRAMES.with(Cell::get) == CLOSE_AT.with(Cell::get)
    }

    fn session_ending(&mut self) -> bool {
        FRAMES.with(Cell::get) >= END_AT.with(Cell::get)
    }
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("phosphor-tui-window-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A saved song with one change since, keeping versions under `dir`.
fn changed_song(dir: &Path) -> (App, PathBuf) {
    let mut app = App::new(EngineConfig { buffer_size: 64, sample_rate: 44100 }, false, false);
    app.versions.turn_on(Some(dir.join("autosave")));
    let song = dir.join("neon.phos");
    assert!(app.do_save(&song.display().to_string()));
    app.create_instrument_track_undoable(InstrumentType::Synth);
    (app, song)
}

fn run(app: &mut App, close_at: u32, end_at: u32) {
    FRAMES.with(|f| f.set(0));
    CLOSE_AT.with(|c| c.set(close_at));
    END_AT.with(|e| e.set(end_at));
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    app.run_on(&mut terminal).unwrap();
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
