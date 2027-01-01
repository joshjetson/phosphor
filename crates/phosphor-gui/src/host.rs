//! The window as the app's screen: a ratatui backend whose cells are kept
//! and drawn with the GPU, and the input the app waits on — the seam in
//! `phosphor_tui::window`.
//!
//! Everything runs on the thread the app runs on, as in the terminal: the
//! app's loop asks for the next event with a wait — a frame's while the
//! screen moves, longer at rest — and the window answers the system for
//! that long (winit's `pump_app_events`), coming back as soon as it has
//! something for the app, so the window never blocks the app and the
//! app's own frame rate is the window's. The window shows its last frame
//! again whenever the system asks (uncovered, resized, a new density)
//! without waiting on the app. A frame that changed nothing sends nothing
//! to the GPU.

use std::io;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
#[cfg(target_os = "macos")]
use winit::platform::macos::{EventLoopBuilderExtMacOS, WindowExtMacOS};
use crossterm::event::Event;
use ratatui::backend::{Backend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use winit::event_loop::EventLoop;
use winit::platform::pump_events::EventLoopExtPumpEvents;

use crate::shell::Shell;

pub struct WindowHost {
    event_loop: EventLoop<()>,
    shell: Shell,
    cursor: Position,
    /// The title as last set — the song, its changes mark, whether the
    /// window has given up drawing — so a frame that is the same sets
    /// nothing.
    shown: Option<(Option<String>, bool, bool)>,
}

/// How long the system gets to open the window before giving up.
const OPENING: Duration = Duration::from_secs(10);

impl WindowHost {
    pub fn open() -> Result<Self> {
        let mut builder = EventLoop::builder();
        // Ours instead, whose Quit asks about unsaved changes.
        #[cfg(target_os = "macos")]
        builder.with_default_menu(false);
        let mut event_loop = builder.build()?;
        let mut shell = Shell::new();
        let started = Instant::now();
        while shell.window.is_none() && shell.failed.is_none() && started.elapsed() < OPENING {
            let _ = event_loop.pump_app_events(Some(Duration::from_millis(10)), &mut shell);
        }
        if let Some(e) = shell.failed.take() {
            return Err(e);
        }
        if shell.window.is_none() {
            return Err(anyhow!("the window did not open"));
        }
        Ok(Self { event_loop, shell, cursor: Position::ORIGIN, shown: None })
    }

    /// Let the system have the time until `until` — the frame the app drew
    /// is shown in there, when the window is asked to redraw — or, with
    /// `for_input`, only until the window has something for the app. One
    /// pump can come back early for the system's own wake-ups; going round
    /// again keeps the app's frame the terminal's, not faster.
    fn pump_until(&mut self, until: Instant, for_input: bool) {
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
            let _ = self.event_loop.pump_app_events(Some(left), &mut self.shell);
            let news = !self.shell.queue.is_empty() || self.shell.close || self.shell.notice.is_some();
            if for_input && (news || crate::session::ending()) {
                return;
            }
        }
    }
}

impl Backend for WindowHost {
    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let grid = &mut self.shell.grid;
        for (x, y, cell) in content {
            if x < grid.cols && y < grid.rows {
                grid.cells[y as usize * grid.cols as usize + x as usize] = cell.clone();
                self.shell.dirty = true;
            }
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.cursor = position.into();
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        self.shell.grid.cells.fill(Cell::default());
        self.shell.dirty = true;
        Ok(())
    }

    fn size(&self) -> io::Result<Size> {
        Ok(Size::new(self.shell.grid.cols, self.shell.grid.rows))
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        let pixels = self.shell.window.as_ref().map_or(Size::ZERO, |w| {
            let inner = w.inner_size();
            Size::new(inner.width.min(u16::MAX as u32) as u16, inner.height.min(u16::MAX as u32) as u16)
        });
        Ok(WindowSize { columns_rows: self.size()?, pixels })
    }

    fn flush(&mut self) -> io::Result<()> {
        // The frame's pictures, drawn with its cells: pictures that moved
        // with no cell changing — a playhead between cells, a meter inside
        // one — are a change to show, the same pictures are none.
        if phosphor_tui::pixels::take(&mut self.shell.overlays) {
            self.shell.dirty = true;
        }
        self.shell.ask_redraw();
        Ok(())
    }
}

impl phosphor_tui::window::Host for WindowHost {
    fn next_event(&mut self, wait: Duration) -> io::Result<Option<Event>> {
        if self.shell.queue.is_empty() {
            if wait.is_zero() {
                // Only what is already waiting: the rest of a burst.
                let _ = self.event_loop.pump_app_events(Some(Duration::ZERO), &mut self.shell);
            } else {
                self.pump_until(Instant::now() + wait, true);
            }
        }
        Ok(self.shell.queue.pop_front())
    }

    fn pause(&mut self, time: Duration) {
        self.pump_until(Instant::now() + time, false);
    }

    fn reduce_motion(&self) -> bool {
        crate::accessibility::reduce_motion()
    }

    fn close_asked(&mut self) -> bool {
        std::mem::take(&mut self.shell.close)
    }

    fn session_ending(&mut self) -> bool {
        crate::session::ending()
    }

    fn song_shown(&mut self, name: Option<&str>, changed: bool) {
        let broken = self.shell.renderer.as_ref().is_some_and(crate::renderer::Renderer::broken);
        if self.shown.as_ref().is_some_and(|(n, c, b)| n.as_deref() == name && *c == changed && *b == broken) {
            return;
        }
        self.shown = Some((name.map(str::to_string), changed, broken));
        let Some(window) = &self.shell.window else { return };
        window.set_title(&crate::title(name, changed, broken, crate::MAC));
        #[cfg(target_os = "macos")]
        window.set_document_edited(changed);
    }

    fn take_notice(&mut self) -> Option<String> {
        self.shell.notice.take()
    }
}
