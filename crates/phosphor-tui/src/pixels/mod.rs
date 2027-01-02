//! Pictures in full resolution, for a window.
//!
//! The terminal's drawing is the one source of truth, and stays exactly
//! what it is. In a window (`phosphor --gui`) a widget that pictures
//! something — a waveform, a clip's notes, the piano roll, a level, a knob
//! — also says here what its cells picture, as [`Shape`]s on the cell
//! grid worked out by the very code that drew the cells. The window draws
//! the cells, then each picture over the cells it takes, in pixels. A cell
//! anything else drew over later (a menu, a flash) no longer matches what
//! the widget left, and is drawn as a cell, over the picture; a widget
//! with no picture is its cells, as in the terminal.
//!
//! In the terminal nothing here runs: [`add`] is one look at a switch
//! that is off, and the picture is never worked out — nothing is kept,
//! counted or allocated (`tests/pixels_off.rs` proves it).

mod shape;
#[cfg(test)]
pub(crate) mod tests;

use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};

use ratatui::buffer::{Buffer, Cell as Glyph};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

pub use shape::{Area, Cover, Ground, Ink, Lit, Overlay, Overlays, Owned, Shape, Span4, GAP};

thread_local! {
    /// On in a window, for the thread the app draws on.
    static ON: Cell<bool> = const { Cell::new(false) };
    /// A cell's width in device pixels: a waveform takes one column of its
    /// picture a pixel.
    static CELL_PX: Cell<u16> = const { Cell::new(8) };
    /// The frame being drawn's pictures.
    static SINK: RefCell<Overlays> = const { RefCell::new(Overlays::new()) };
}

/// Turn the pictures on for this thread: a window is drawing it.
pub fn switch_on() {
    ON.with(|on| on.set(true));
}

/// The window's cells are `px` device pixels wide.
pub fn set_cell_width(px: u16) {
    CELL_PX.with(|c| c.set(px.max(1)));
}

/// Whether pictures are wanted at all: only in a window.
#[inline]
#[must_use]
pub fn on() -> bool {
    ON.with(Cell::get)
}

/// How many columns a waveform takes per cell: one a device pixel.
#[must_use]
pub(crate) fn columns_per_cell() -> usize {
    usize::from(CELL_PX.with(Cell::get))
}

/// A new frame: the last one's pictures go, and the theme's ground is noted
/// for the window's glow.
pub(crate) fn begin() {
    if on() {
        SINK.with(|s| {
            let mut sink = s.borrow_mut();
            sink.clear();
            sink.ground = Some(Ground { colour: crate::theme::bg_val(), light: crate::theme::light_ground() });
        });
    }
}

/// How much brighter than everything else the window's glow lights what
/// the player is changing or holding: the focused knob or value, a note
/// or clip under the cursor, a control locked for turning.
pub(crate) const FOCUS: f32 = 2.6;
/// A control held or locked for turning: brighter still, as the one thing
/// the keys are changing.
pub(crate) const HELD: f32 = 3.4;
/// And what moves on its own that the eye follows: the playhead.
pub(crate) const MOVING: f32 = 1.6;
/// The transport bar at rest, a panel's worth brighter than the screen:
/// its values, its lamps and its meter softly lit, and whatever is off
/// (drawn dim) still giving off nothing.
pub(crate) const PANEL: f32 = 2.2;
/// What the transport says is happening now — playing, recording, the beat
/// being played: the brightest light on the screen.
pub(crate) const HOT: f32 = 3.4;

/// The cells `area` are what the player is working on — the very cells the
/// terminal marks as the cursor or the focus — and glow `strength` times
/// brighter in a window. Nothing happens outside a window.
#[inline]
pub(crate) fn light(area: Rect, strength: f32) {
    if on() && !area.is_empty() {
        SINK.with(|s| s.borrow_mut().lit.push(Lit { area: area.into(), strength }));
    }
}

/// The frame's pictures into `shown`, where the window keeps what it shows;
/// `true` when they are not what it showed, so the window draws again. The
/// same pictures as last time change nothing, as the same cells do.
pub fn take(shown: &mut Overlays) -> bool {
    SINK.with(|s| {
        let mut s = s.borrow_mut();
        let changed = *s != *shown;
        if changed {
            std::mem::swap(&mut *s, shown);
        }
        s.clear();
        changed
    })
}

/// Which of its cells a picture takes over: the ones whose symbol it
/// draws in pixels. The rest keep their symbols, drawn over the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Takes {
    /// Braille dots and blanks: a clip's miniature, a knob's ring — the
    /// clip's number and the knob's value stay words.
    Braille,
    /// Those, the block elements and shades, box lines and the middle
    /// dot: everything a meter, a fader or the roll's grid is drawn with.
    Ink,
    /// Blanks and these marks only: a fader's notch beside its cap.
    Marks(&'static [char]),
    /// What [`Self::Ink`] takes, and the marks a plot draws with: the dot
    /// on a curve and the FM feedback loop. Words stay words.
    Plot,
    /// None: a picture laid over the cells, every symbol drawn over it —
    /// the mouse's see-through selection box.
    Nothing,
}

impl Takes {
    fn takes(self, symbol: &str) -> bool {
        let mut chars = symbol.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return symbol.is_empty() && self != Self::Nothing };
        let braille = c == ' ' || ('\u{2800}'..='\u{28FF}').contains(&c);
        match self {
            Self::Braille => braille,
            Self::Ink => Self::ink(c),
            Self::Plot => Self::ink(c) || c == '\u{25CF}' || c == '\u{21BA}',
            Self::Marks(marks) => c == ' ' || marks.contains(&c),
            Self::Nothing => false,
        }
    }

    fn ink(c: char) -> bool {
        c == ' ' || ('\u{2800}'..='\u{28FF}').contains(&c) || ('\u{2500}'..='\u{259F}').contains(&c) || c == '\u{00B7}'
    }
}

/// Something is drawn over `area` — a menu, a card, a question: the
/// pictures made before it are kept out of it, even where its cells look
/// just like what was under them. Nothing happens outside a window.
#[inline]
pub(crate) fn cover(area: Rect) {
    if on() {
        SINK.with(|s| {
            let mut sink = s.borrow_mut();
            let after = sink.overlays.len() as u32;
            sink.covers.push(Cover { area: area.into(), after });
        });
    }
}

/// What a cell looks like, in a number: its symbol, colours and
/// modifiers, but for an underline — the pointer's hover mark, which the
/// window draws over a picture as it does over a cell.
#[must_use]
pub fn print(cell: &Glyph) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    cell.symbol().hash(&mut h);
    cell.fg.hash(&mut h);
    cell.bg.hash(&mut h);
    (cell.modifier - Modifier::UNDERLINED).bits().hash(&mut h);
    h.finish()
}

/// Say what `area`'s cells picture, once the widget has drawn them into
/// `buf`: `draw` lays the shapes. Nothing at all happens outside a window.
#[inline]
pub(crate) fn add(buf: &Buffer, area: Rect, takes: Takes, draw: impl FnOnce(&mut Pen)) {
    if on() {
        add_now(buf, area, takes, false, draw);
    }
}

/// [`add`] for a panel: said once what is in it has been drawn, so its
/// cells are as they stay, and drawn under the pictures of what is in it.
#[inline]
pub(crate) fn add_under(buf: &Buffer, area: Rect, takes: Takes, draw: impl FnOnce(&mut Pen)) {
    if on() {
        add_now(buf, area, takes, true, draw);
    }
}

fn add_now(buf: &Buffer, area: Rect, takes: Takes, under: bool, draw: impl FnOnce(&mut Pen)) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    SINK.with(|s| {
        let mut sink = s.borrow_mut();
        let (cells, shapes) = (sink.cells.len(), sink.shapes.len());
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let cell = &buf[(x, y)];
                sink.cells.push(Owned { print: print(cell), takes: takes.takes(cell.symbol()), ground: None });
            }
        }
        let mut pen = Pen { sink: &mut sink, area, first: cells };
        draw(&mut pen);
        if sink.shapes.len() == shapes {
            // Nothing to picture: the cells are the picture.
            sink.cells.truncate(cells);
            return;
        }
        let overlay = Overlay {
            area: area.into(),
            cells: [cells as u32, sink.cells.len() as u32],
            shapes: [shapes as u32, sink.shapes.len() as u32],
            under,
        };
        sink.overlays.push(overlay);
    });
}

/// What a widget lays its picture with.
pub(crate) struct Pen<'a> {
    sink: &'a mut Overlays,
    area: Rect,
    first: usize,
}

impl Pen<'_> {
    pub fn shape(&mut self, shape: Shape) {
        self.sink.shapes.push(shape);
    }

    /// The ground under the picture at cell `(x, y)`, where it is not the
    /// cell's own.
    pub fn ground(&mut self, x: u16, y: u16, colour: Color) {
        if self.area.contains((x, y).into()) {
            let i = (y - self.area.y) as usize * self.area.width as usize + (x - self.area.x) as usize;
            self.sink.cells[self.first + i].ground = Some(colour);
        }
    }

    /// A waveform over `at`, its columns' tops and bottoms as fractions of
    /// the height from the top.
    pub fn wave(&mut self, at: Span4, ink: Ink, columns: impl IntoIterator<Item = (f32, f32)>) {
        let from = self.sink.values.len();
        for (top, bottom) in columns {
            self.sink.values.extend([top, bottom]);
        }
        let to = self.sink.values.len();
        if to > from {
            self.shape(Shape::Wave { at, columns: [from as u32, to as u32], ink });
        }
    }

    /// The heights of `height` across `at`, a point every two device
    /// pixels, as a curve's points: `height` answers, for x 0..1 across,
    /// the height 0..1 up from the bottom, or `None` for a gap — the very
    /// function a terminal's plot is drawn from. Clamped, as the plot
    /// clamps it, so a curve pushed past the box flattens on its edge.
    pub fn sample(&mut self, at: Span4, height: &dyn Fn(f64) -> Option<f64>) -> [u32; 2] {
        let n = (((at[2] - at[0]) * columns_per_cell() as f32 / 2.0).ceil() as usize).max(2);
        let from = self.sink.values.len();
        let span = (n - 1) as f64;
        for i in 0..n {
            let y = height(i as f64 / span).filter(|y| y.is_finite());
            self.sink.values.push(y.map_or(GAP, |y| (1.0 - y.clamp(0.0, 1.0)) as f32));
        }
        [from as u32, self.sink.values.len() as u32]
    }

    /// A curve's points given outright, each a height from the top as a
    /// fraction of its box.
    pub fn points(&mut self, heights: impl IntoIterator<Item = f32>) -> [u32; 2] {
        let from = self.sink.values.len();
        self.sink.values.extend(heights);
        [from as u32, self.sink.values.len() as u32]
    }

    /// A smooth curve of `height` (see [`Self::sample`]) over `at`, `width`
    /// hairs across, the ground under it shaded from `fill`'s first ink at
    /// the top to its second at the bottom when there is one. Answers the
    /// points, for a caller that lights a stretch of them.
    pub fn curve(&mut self, at: Span4, width: f32, ink: Ink, fill: Option<(Ink, Ink)>, height: &dyn Fn(f64) -> Option<f64>) -> [u32; 2] {
        let points = self.sample(at, height);
        if let Some((top, bottom)) = fill {
            self.shape(Shape::Fill { at, points, base: 1.0, top, bottom });
        }
        self.shape(Shape::Curve { at, points, width, ink });
        points
    }
}
