//! The screen's cells to pixels: the fonts, the atlas they are drawn into
//! ([`Frame`]), and the GPU that shows the result ([`Renderer`]).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use anyhow::Result;
use phosphor_tui::pixels::Overlays;
use ratatui::buffer::Cell;
use winit::window::Window;

use crate::atlas::Atlas;
use crate::claims::{self, Claim};
use crate::picture;
use crate::colour::DEFAULT_BG;
use crate::glow::{self, Glow};
use crate::glyphs::Fonts;
use crate::gpu::{Gpu, Painter};
use crate::grid::CellSize;
use crate::scene::{self, Quad, Screen};

/// Everything a frame is built from, short of the GPU.
pub struct Frame {
    fonts: Fonts,
    /// Pixels to the em, on this screen.
    px: f32,
    pub cell: CellSize,
    atlas: Atlas,
    pub quads: Vec<Quad>,
    /// The cells the pictures take, and the pictures' own quads, kept for
    /// the room they made.
    claims: Vec<Claim>,
    first: Vec<u32>,
    pictures: Vec<Quad>,
    /// How much brighter each cell glows, kept for the room it made.
    lit: Vec<f32>,
}

impl Frame {
    pub fn new(fonts: Fonts, px: f32) -> Self {
        let cell = CellSize::from_metrics(fonts.metrics(px));
        let atlas = Atlas::new(cell);
        Self { fonts, px, cell, atlas, quads: Vec::new(), claims: Vec::new(), first: Vec::new(), pictures: Vec::new(), lit: Vec::new() }
    }

    /// A new text size, or a display of another density: every picture is
    /// drawn again at the new size.
    pub fn set_px(&mut self, px: f32) {
        self.px = px;
        self.cell = CellSize::from_metrics(self.fonts.metrics(px));
        self.atlas.reset(self.cell);
    }

    /// A new device: every picture is drawn and sent again.
    pub fn restart(&mut self) {
        self.atlas.reset(self.cell);
    }

    /// Build the quads for `cells` (`cols` by `rows`) and the `overlays`'
    /// pictures over them in a window `inner` device pixels inside, and
    /// send the painter what the atlas gained.
    pub fn build(&mut self, cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, inner: (u32, u32), painter: &Painter) {
        claims::claims(cells, cols, rows, overlays, &mut self.claims, &mut self.first);
        picture::build(overlays, self.cell, &mut self.pictures);
        let screen = Screen { cells, cols, rows, cell: self.cell, inner };
        if !self.build_quads(&screen) {
            // The atlas filled up: start it again with only this frame's.
            self.atlas.reset(self.cell);
            self.build_quads(&screen);
        }
        glow::light_up(&mut self.quads, overlays, self.cell, (cols, rows), &mut self.lit);
        if let Some(rows) = self.atlas.take_dirty() {
            painter.upload_atlas(&self.atlas.pixels, rows);
        }
    }

    /// False when the atlas ran out of room part way.
    fn build_quads(&mut self, screen: &Screen) -> bool {
        let Self { fonts, px, cell, atlas, quads, claims, pictures, .. } = self;
        let mut full = false;
        scene::build(
            screen,
            claims,
            pictures,
            |symbol, style, wide| {
                // A wide symbol squeezed into the last column is drawn
                // apart from the same symbol at its full width.
                let index = style.index() | usize::from(wide > 1) << 2;
                atlas.get(symbol, index).or_else(|| {
                    let picture = fonts.draw(symbol, style, *cell, wide, *px);
                    let slot = atlas.insert(symbol, index, &picture);
                    full |= slot.is_none();
                    slot
                })
            },
            quads,
        );
        !full
    }
}

pub struct Renderer {
    pub frame: Frame,
    gpu: Gpu,
    window: Arc<Window>,
    /// The GPU has been started again once already.
    restarted: bool,
    /// It failed again, or could not be started again: nothing more is
    /// drawn, and the app carries on without a picture — still saveable,
    /// still asking before it quits.
    broken: bool,
}

impl Renderer {
    pub fn new(window: Arc<Window>, fonts: Fonts, px: f32) -> Result<Self> {
        Ok(Self { frame: Frame::new(fonts, px), gpu: Gpu::new(window.clone())?, window, restarted: false, broken: false })
    }

    /// Whether the window has given up drawing.
    pub fn broken(&self) -> bool {
        self.broken
    }

    /// After the GPU failed: start it again, once. Everything the atlas
    /// held is drawn again into the new device.
    fn recover(&mut self) {
        if self.restarted {
            self.broken = true;
            return;
        }
        self.restarted = true;
        match Gpu::new(self.window.clone()) {
            Ok(gpu) => {
                self.gpu = gpu;
                self.frame.restart();
                phosphor_tui::debug_log::log("WINDOW", "the GPU was started again");
            }
            Err(e) => {
                phosphor_tui::debug_log::log("WINDOW", &format!("the GPU would not start again: {e}"));
                self.broken = true;
            }
        }
    }

    pub fn cell(&self) -> CellSize {
        self.frame.cell
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    pub fn draw(&mut self, cells: &[Cell], cols: u16, rows: u16, overlays: &Overlays, inner: (u32, u32), glow: Glow) -> Result<()> {
        if self.gpu.failed.load(Ordering::SeqCst) {
            self.recover();
        }
        if self.broken {
            return Ok(());
        }
        self.frame.build(cells, cols, rows, overlays, inner, &self.gpu.painter);
        let look = glow::look(glow, overlays.ground, self.frame.cell);
        self.gpu.render(&self.frame.quads, DEFAULT_BG, &look)
    }
}
