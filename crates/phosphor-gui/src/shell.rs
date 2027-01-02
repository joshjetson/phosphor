//! The window itself: what it hears from the system, turned into the
//! terminal's events for the app, and the screen drawn when it changes.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use crossterm::event::Event;
use phosphor_tui::pixels::Overlays;
use ratatui::buffer::Cell;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{Fullscreen, Window, WindowId};

use crate::glow::Glow;
use crate::glyphs::Fonts;
use crate::grid::{self, CellSize};
use crate::keys::{self, Press};
use crate::pointer::Pointer;
use crate::renderer::Renderer;
use crate::shortcuts::{self, Shortcut};
use crate::{prefs, MAC};

/// The screen as the app last drew it, cell by cell.
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
}

impl Grid {
    /// `cols` × `rows` of what was there, blank where it is new: what the
    /// window shows until the app redraws at the new size.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let mut cells = vec![Cell::default(); cols as usize * rows as usize];
        for y in 0..rows.min(self.rows) as usize {
            for x in 0..cols.min(self.cols) as usize {
                cells[y * cols as usize + x] = self.cells[y * self.cols as usize + x].clone();
            }
        }
        (self.cols, self.rows, self.cells) = (cols, rows, cells);
    }
}

pub struct Shell {
    pub window: Option<Arc<Window>>,
    pub renderer: Option<Renderer>,
    /// Why the window could not be made, if it could not.
    pub failed: Option<anyhow::Error>,
    fonts: Option<Fonts>,
    pub points: f32,
    /// How much the window glows, the player's choice.
    glow: Glow,
    pub grid: Grid,
    /// The pictures the app drew with the grid, in full resolution.
    pub overlays: Overlays,
    /// The app has drawn something the window has not shown yet.
    pub dirty: bool,
    /// Covered or minimised: nothing is drawn (a hidden surface can make
    /// the draw wait), and the last frame is drawn when it shows again.
    hidden: bool,
    pub queue: VecDeque<Event>,
    pointer: Pointer,
    mods: ModifiersState,
    pub close: bool,
    pub notice: Option<String>,
    drops: Vec<PathBuf>,
    clipboard: Option<arboard::Clipboard>,
}

impl Shell {
    pub fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            failed: None,
            fonts: Some(Fonts::bundled()),
            points: prefs::text_size(),
            glow: prefs::glow(),
            grid: Grid { cols: 0, rows: 0, cells: Vec::new() },
            overlays: Overlays::new(),
            dirty: true,
            hidden: false,
            queue: VecDeque::new(),
            pointer: Pointer::default(),
            mods: ModifiersState::empty(),
            close: false,
            notice: None,
            drops: Vec::new(),
            clipboard: None,
        }
    }

    fn scale(&self) -> f64 {
        self.window.as_ref().map_or(1.0, |w| w.scale_factor())
    }

    fn cell(&self) -> Option<CellSize> {
        self.renderer.as_ref().map(Renderer::cell)
    }

    fn make_window(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
        let fonts = self.fonts.take().expect("the window is made once");
        // The cell at the primary screen's density, for the first size.
        let scale = event_loop.primary_monitor().map_or(1.0, |m| m.scale_factor());
        let cell = CellSize::from_metrics(fonts.metrics(grid::pixels(self.points, scale)));
        let screen = event_loop.primary_monitor().map(|m| (m.size().width, m.size().height));
        let first = grid::first_inner(cell, screen);
        let size = prefs::window_size()
            .map_or(PhysicalSize::new(first.0, first.1).to_logical::<f64>(scale), |(w, h)| LogicalSize::new(w, h));
        let min = grid::min_inner(cell);
        let attributes = crate::icon::attributes(
            Window::default_attributes()
                .with_title("Phosphor")
                .with_inner_size(size)
                .with_min_inner_size(PhysicalSize::new(min.0, min.1).to_logical::<f64>(scale))
                .with_theme(Some(winit::window::Theme::Dark)),
        );
        let window = Arc::new(event_loop.create_window(attributes)?);
        let renderer = Renderer::new(window.clone(), fonts, grid::pixels(self.points, window.scale_factor()))?;
        self.clipboard = arboard::Clipboard::new().ok();
        crate::session::install(&window);
        self.window = Some(window);
        self.renderer = Some(renderer);
        self.fit();
        #[cfg(target_os = "macos")]
        {
            crate::menu::install();
            crate::icon::show_in_dock();
        }
        Ok(())
    }

    /// The grid for the window as it is now; the app hears of a new size
    /// as a terminal's resize.
    fn fit(&mut self) {
        let (Some(window), Some(cell)) = (&self.window, self.cell()) else { return };
        // A waveform takes a column of its picture a pixel.
        phosphor_tui::pixels::set_cell_width(cell.w.min(u32::from(u16::MAX)) as u16);
        let inner = window.inner_size();
        let (cols, rows) = grid::grid((inner.width, inner.height), cell);
        if (cols, rows) != (self.grid.cols, self.grid.rows) {
            let first = self.grid.cols == 0;
            self.grid.resize(cols, rows);
            if !first {
                self.queue.push_back(Event::Resize(cols, rows));
            }
        }
        self.dirty = true;
    }

    /// Ask for the grid to be shown, when the app has drawn something new.
    /// The drawing happens in the window's redraw, inside the system's
    /// own turn: a Mac shows nothing presented outside one.
    pub fn ask_redraw(&mut self) {
        if let (true, false, Some(window)) = (self.dirty, self.hidden, &self.window) {
            window.request_redraw();
        }
    }

    /// Show the grid now, if there is anything new and the window shows.
    fn draw(&mut self) {
        if !self.dirty || self.hidden {
            return;
        }
        let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) else { return };
        let inner = window.inner_size();
        if inner.width == 0 || inner.height == 0 {
            return;
        }
        let g = &self.grid;
        if let Err(e) = renderer.draw(&g.cells, g.cols, g.rows, &self.overlays, (inner.width, inner.height), self.glow) {
            phosphor_tui::debug_log::log("WINDOW", &format!("draw failed: {e}"));
            return;
        }
        self.dirty = false;
    }

    /// A new text size or screen density: the cells are measured again,
    /// the window's minimum follows, and the grid is fitted to them.
    fn measure(&mut self) {
        let scale = self.scale();
        let (Some(window), Some(renderer)) = (&self.window, &mut self.renderer) else { return };
        renderer.frame.set_px(grid::pixels(self.points, scale));
        let min = grid::min_inner(renderer.cell());
        window.set_min_inner_size(Some(PhysicalSize::new(min.0, min.1)));
        self.fit();
    }

    fn shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::Bigger | Shortcut::Smaller | Shortcut::ActualSize => {
                self.points = match shortcut {
                    Shortcut::Bigger => grid::step_points(self.points, true),
                    Shortcut::Smaller => grid::step_points(self.points, false),
                    _ => grid::DEFAULT_POINTS,
                };
                prefs::keep_text_size(self.points);
                self.measure();
                self.notice = Some(shortcuts::size_words(self.points, MAC));
            }
            Shortcut::Paste => {
                if let Some(text) = self.clipboard.as_mut().and_then(|c| c.get_text().ok()).filter(|t| !t.is_empty()) {
                    self.queue.push_back(Event::Paste(text));
                }
            }
            Shortcut::Glow => {
                self.glow = self.glow.next();
                prefs::keep_glow(self.glow);
                let light = self.overlays.ground.is_some_and(|g| g.light);
                self.notice = Some(self.glow.words(light, MAC));
                self.dirty = true;
            }
            Shortcut::Close => self.close = true,
            Shortcut::FullScreen => {
                if let Some(window) = &self.window {
                    let next = if window.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) };
                    window.set_fullscreen(next);
                }
            }
        }
    }

    fn mouse(&mut self, event: Option<crossterm::event::MouseEvent>) {
        if let Some(event) = event.filter(|_| phosphor_tui::window::wants_mouse()) {
            self.queue.push_back(Event::Mouse(event));
        }
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() && self.failed.is_none() {
            if let Err(e) = self.make_window(event_loop) {
                self.failed = Some(e);
            }
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close = true,
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size.width, size.height);
                }
                if let Some(window) = &self.window {
                    let logical = size.to_logical::<f64>(window.scale_factor());
                    if window.fullscreen().is_none() && !window.is_maximized() {
                        prefs::keep_window_size(logical.width, logical.height);
                    }
                }
                self.fit();
                // Drawn at once, so a window being dragged bigger shows the
                // screen it has rather than a stretched one.
                self.draw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.measure(),
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                self.dirty |= !hidden;
            }
            WindowEvent::RedrawRequested => {
                self.dirty = true;
                self.draw();
            }
            WindowEvent::ModifiersChanged(mods) => self.mods = mods.state(),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                let base = event.key_without_modifiers();
                if event.state == ElementState::Pressed {
                    if let Some(shortcut) = shortcuts::shortcut(&base, self.mods, MAC) {
                        return self.shortcut(shortcut);
                    }
                }
                let press = Press {
                    key: &event.logical_key,
                    base: &base,
                    text: event.text.as_deref(),
                    mods: self.mods,
                    state: event.state,
                    repeat: event.repeat,
                };
                if let Some(key) = keys::translate(&press, MAC, phosphor_tui::window::wants_key_releases()) {
                    self.queue.push_back(Event::Key(key));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (Some(cell), g) = (self.cell(), &self.grid) else { return };
                let at = grid::cell_at((position.x, position.y), cell, (g.cols, g.rows));
                let moved = self.pointer.moved(at, self.mods);
                self.mouse(moved);
            }
            WindowEvent::CursorLeft { .. } => self.pointer.left(),
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = self.pointer.button(button, state == ElementState::Pressed, self.mods);
                self.mouse(pressed);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let line = self.cell().map_or(18.0, |c| c.h as f64);
                for event in self.pointer.wheel(delta, line, self.mods) {
                    self.mouse(Some(event));
                }
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.pointer.let_go();
                }
                if phosphor_tui::window::wants_key_releases() {
                    self.queue.push_back(if focused { Event::FocusGained } else { Event::FocusLost });
                }
            }
            WindowEvent::DroppedFile(path) => self.drops.push(path),
            _ => {}
        }
    }

    /// The system has said all it had: files dropped together go to the
    /// app as one paste, the way a terminal pastes them.
    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        // A new text size, or the window shown again, with nothing new
        // from the app: the screen it has is drawn again.
        self.ask_redraw();
        // The Dock's Quit, caught on its way past (`session`): the app's
        // own quit, as the close button is.
        self.close |= crate::session::take_quit();
        if !self.drops.is_empty() {
            let text = shortcuts::dropped(&self.drops, cfg!(windows));
            self.drops.clear();
            self.queue.push_back(Event::Paste(text));
        }
    }
}
