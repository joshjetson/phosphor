//! The screen's cells to pixels: the fonts, the atlas they are drawn into
//! ([`Frame`]), and the GPU that shows the result ([`Renderer`]).

use std::sync::Arc;

use anyhow::Result;
use ratatui::buffer::Cell;
use winit::window::Window;

use crate::atlas::Atlas;
use crate::colour::DEFAULT_BG;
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
}

impl Frame {
    pub fn new(fonts: Fonts, px: f32) -> Self {
        let cell = CellSize::from_metrics(fonts.metrics(px));
        Self { fonts, px, cell, atlas: Atlas::new(cell), quads: Vec::new() }
    }

    /// A new text size, or a display of another density: every picture is
    /// drawn again at the new size.
    pub fn set_px(&mut self, px: f32) {
        self.px = px;
        self.cell = CellSize::from_metrics(self.fonts.metrics(px));
        self.atlas.reset(self.cell);
    }

    /// Build the quads for `cells` (`cols` by `rows`) in a window `inner`
    /// device pixels inside, and send the painter what the atlas gained.
    pub fn build(&mut self, cells: &[Cell], cols: u16, rows: u16, inner: (u32, u32), painter: &Painter) {
        let screen = Screen { cells, cols, rows, cell: self.cell, inner };
        if !self.build_quads(&screen) {
            // The atlas filled up: start it again with only this frame's.
            self.atlas.reset(self.cell);
            self.build_quads(&screen);
        }
        if let Some(rows) = self.atlas.take_dirty() {
            painter.upload_atlas(&self.atlas.pixels, rows);
        }
    }

    /// False when the atlas ran out of room part way.
    fn build_quads(&mut self, screen: &Screen) -> bool {
        let Self { fonts, px, cell, atlas, quads } = self;
        let mut full = false;
        scene::build(
            screen,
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
}

impl Renderer {
    pub fn new(window: Arc<Window>, fonts: Fonts, px: f32) -> Result<Self> {
        Ok(Self { frame: Frame::new(fonts, px), gpu: Gpu::new(window)? })
    }

    pub fn cell(&self) -> CellSize {
        self.frame.cell
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    pub fn draw(&mut self, cells: &[Cell], cols: u16, rows: u16, inner: (u32, u32)) -> Result<()> {
        self.frame.build(cells, cols, rows, inner, &self.gpu.painter);
        self.gpu.render(&self.frame.quads, DEFAULT_BG)
    }
}
