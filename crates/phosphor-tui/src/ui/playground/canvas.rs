//! The canvas on the screen: how big the circles are drawn, where the
//! canvas's units land on the screen's cells and back, and which circles a
//! screen shows whole.
//!
//! A unit is a cell at the smallest circle size; a larger size draws each
//! unit as many cells as its circles are larger — the four sizes' pitches
//! are 8×4, 14×7, 18×9 and 22×11 cells, one shape scaled, so a layout keeps
//! its shape at every size. The size is the largest at which every circle
//! fits, chosen again only when the screen's size or the number of
//! circles changes: never by a move, which would make the whole canvas
//! jump under the hand.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use phosphor_app::playground::canvas::{Grid, Place, PITCH};
use phosphor_app::playground::screen::View;
use phosphor_app::playground::PlaygroundState;

use super::super::kit::put_str;
use super::circle::{draw_ring, Ink, SIZES};
use crate::state::NavState;
use crate::theme;

/// The mixer strip's rows, under the circles' room.
pub(super) const MIXER_ROWS: u16 = 2;

/// How the canvas is laid on a screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shape {
    /// Which of [`SIZES`].
    pub(crate) size: usize,
    /// The circles' room.
    pub(crate) grid: Rect,
    /// Cells a unit takes at this size.
    scale: f32,
    /// What the screen's state keeps of it.
    pub(crate) view: View,
}

/// Cells a unit takes at circle size `size`.
fn scale_of(size: usize) -> f32 {
    f32::from(SIZES[size].0 + 2) / f32::from(PITCH.x)
}

/// The canvas's units a room `grid` shows at circle size `size`, across
/// and down — a column kept at the left for the wires coming in.
fn units(grid: Rect, size: usize) -> Place {
    let k = scale_of(size);
    Place::new((f32::from(grid.width.saturating_sub(1)) / k) as u16, (f32::from(grid.height) / k) as u16)
}

/// The grid circles with no place of their own stand in at a size.
struct Laid {
    grid: Grid,
    /// Every circle fits at this size.
    fits: bool,
    /// The cells the grid is drawn off its units — see [`View::nudge`].
    nudge: (i16, i16),
    /// Its rows go past the room, so it scrolls a row at a time: the
    /// canvas's units the room shows down are its whole rows.
    rows: Option<u16>,
}

/// The grid at size `size` for `cells` circles: as many across as fit,
/// centred in the room as they always were — to the cell, its centring
/// rounded to units and the rest made up by [`Laid::nudge`]. One that
/// scrolls starts at the top unit, so a scroll of whole rows keeps them
/// where they always were.
fn grid_at(grid: Rect, size: usize, cells: usize) -> Laid {
    let (w, h) = SIZES[size];
    let pitch = (w + 2, h + 1);
    let cols = usize::from(grid.width / pitch.0).max(1);
    let rows = usize::from(grid.height / pitch.1).max(1);
    let fits = cols * rows >= cells && grid.height >= pitch.1 && grid.width >= pitch.0;
    let scrolls = cells.div_ceil(cols) > rows;
    let used = (cells.min(cols) as u16, cells.div_ceil(cols).min(rows) as u16);
    let pad = (grid.width.saturating_sub(used.0 * pitch.0) / 2, grid.height.saturating_sub(used.1 * pitch.1) / 2);
    let k = scale_of(size);
    let units = |cells: u16| (f32::from(cells) / k).round() as u16;
    let from = Place::new(units(pad.0), if scrolls { 0 } else { units(pad.1) });
    let drawn = |units: u16| (f32::from(units) * k).round() as i16;
    let nudge = (pad.0 as i16 - drawn(from.x), pad.1 as i16 - drawn(from.y));
    Laid { grid: Grid { cols, from }, fits, nudge, rows: scrolls.then_some(rows as u16) }
}

/// The canvas laid in the playground's `body` for the circles of `nav`:
/// at the size its screen state chose for this screen and these circles,
/// or — chosen afresh — the largest at which every one of them fits, else
/// the smallest, scrolled.
pub(crate) fn shape(body: Rect, nav: &NavState) -> Shape {
    let grid = Rect { y: body.y + 1, height: body.height.saturating_sub(1 + MIXER_ROWS), ..body };
    let pg = &nav.playground;
    let screen = &nav.playground_screen;
    let key = (body.width, body.height, pg.slots.len());
    let kept = screen.view.zoom.filter(|&(_, was)| was == key);
    let size = kept.map_or_else(|| fit(grid, pg, screen.anchor), |(size, _)| size);
    let laid = grid_at(grid, size, pg.slots.len() + 1);
    let mut room = units(grid, size);
    // Circles just given places keep the grid's nudge, so the first move
    // moves nothing else, until the size is chosen again.
    let mut nudge = if kept.is_some() { screen.view.nudge } else { (0, 0) };
    if !pg.pinned() {
        nudge = laid.nudge;
        room.y = laid.rows.map_or(room.y, |rows| rows * PITCH.y);
    }
    Shape::laid(grid, View { grid: laid.grid, size: room, zoom: Some((size, key)), nudge, ..screen.view })
}

/// The largest circle size at which every circle and the add circle fit
/// in `grid`, else the smallest.
fn fit(grid: Rect, pg: &PlaygroundState, anchor: usize) -> usize {
    let cells = pg.slots.len() + 1;
    (0..SIZES.len())
        .rev()
        .find(|&size| {
            let laid = grid_at(grid, size, cells);
            if !pg.pinned() {
                return laid.fits;
            }
            let (room, far) = (units(grid, size), pg.extent(laid.grid, anchor));
            far.x <= room.x && far.y <= room.y && grid.height > SIZES[size].1
        })
        .unwrap_or(0)
}

impl Shape {
    /// The canvas laid in the room `grid` as `view` says: the last frame's,
    /// with the room its hit map says the canvas took, is what the
    /// pointer's cells are read against.
    pub(crate) fn laid(grid: Rect, view: View) -> Self {
        let size = view.zoom.map_or(0, |(size, _)| size);
        Self { size, grid, scale: scale_of(size), view }
    }

    /// The cells a circle's ring takes, across and down.
    pub(crate) fn ring_size(&self) -> (u16, u16) {
        SIZES[self.size]
    }

    /// The cell a place's ring has its top left on, scrolled — off the
    /// screen as readily as on it.
    pub(crate) fn cell(&self, at: Place) -> (i32, i32) {
        let (pan, nudge) = (self.view.pan, self.view.nudge);
        let along = |v: u16, p: u16| ((f32::from(v) - f32::from(p)) * self.scale).round() as i32;
        let (x, y) = self.origin();
        (x + i32::from(nudge.0) + along(at.x, pan.x), y + i32::from(nudge.1) + along(at.y, pan.y))
    }

    /// The cell the canvas's first unit is drawn on, unscrolled: a column
    /// in from the room's left, for the wires coming into the first
    /// circles.
    fn origin(&self) -> (i32, i32) {
        (i32::from(self.grid.x) + 1, i32::from(self.grid.y))
    }

    /// The place whose ring's top left is drawn on cell `x`, `y`, to the
    /// nearest unit and held on the canvas.
    pub(crate) fn place_at(&self, (x, y): (i32, i32)) -> Place {
        let (pan, nudge) = (self.view.pan, self.view.nudge);
        let (ox, oy) = self.origin();
        let back = |c: i32, from: i32| ((c - from) as f32 / self.scale).round() as i32;
        pan.moved(back(x, ox + i32::from(nudge.0)), back(y, oy + i32::from(nudge.1)))
    }

    /// A circle at `at`'s ring, when the whole circle — ring, name and the
    /// marks beside them — is on the screen; a circle cut by the room's
    /// edge is not drawn, and is counted with those the scroll hides.
    pub(crate) fn ring(&self, at: Place) -> Option<Rect> {
        let (x, y) = self.cell(at);
        let (w, h) = self.ring_size();
        let room = self.grid;
        let inside = x >= i32::from(room.x)
            && y >= i32::from(room.y)
            && x + i32::from(w) < i32::from(room.right())
            && y + i32::from(h) < i32::from(room.bottom());
        inside.then(|| Rect::new(x as u16, y as u16, w, h))
    }
}

/// The circle whose ring or name is under cell `at`, among those drawn.
pub(super) fn aimed_at(shape: &Shape, nav: &NavState, (x, y): (u16, u16)) -> Option<usize> {
    let (pg, anchor) = (&nav.playground, nav.playground_screen.anchor);
    (0..pg.slots.len()).find(|&i| {
        let ring = shape.ring(pg.place(i, shape.view.grid, anchor));
        ring.is_some_and(|r| Rect { height: r.height + 1, ..r }.contains((x, y).into()))
    })
}

/// Where the circle being carried would land, when that is not where it
/// is — it covers another: an empty ring there, so the put down is never a
/// surprise. Looking for the free place is a search round it, a frame's
/// worth only while a carried circle covers another.
pub(super) fn landing(buf: &mut Buffer, shape: &Shape, pg: &PlaygroundState, index: usize) {
    let (Some(at), Some(land)) = (pg.slots.get(index).and_then(|s| s.at), pg.landing(index)) else { return };
    if at == land {
        return;
    }
    if let Some(ring) = shape.ring(land) {
        let quiet = theme::quiet_val();
        draw_ring(buf, (ring.x, ring.y), shape.size, &Ink { lit: quiet, unlit: quiet, from: 0.0 });
    }
}

/// Blank `area`: the room a circle takes, the wires behind it hidden.
pub(super) fn clear(buf: &mut Buffer, area: Rect) {
    let area = area.intersection(buf.area);
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            buf[(x, y)].set_char(' ').set_style(theme::bg());
        }
    }
}

/// The circles the scroll hides, by the way they lie off the room.
#[derive(Default)]
pub(super) struct Hidden {
    above: usize,
    below: usize,
    left: usize,
    right: usize,
}

impl Hidden {
    /// A circle at `place` not drawn: counted the way it lies off the room.
    pub(super) fn count(&mut self, shape: &Shape, place: Place) {
        let (x, y) = shape.cell(place);
        let (_, h) = shape.ring_size();
        let room = shape.grid;
        if y < i32::from(room.y) {
            self.above += 1;
        } else if y + i32::from(h) >= i32::from(room.bottom()) {
            self.below += 1;
        } else if x < i32::from(room.x) {
            self.left += 1;
        } else {
            self.right += 1;
        }
    }

    /// Said at the room's edges: above and below at the right, as they
    /// always were, and either side on its middle row.
    pub(super) fn say(&self, buf: &mut Buffer, room: Rect) {
        let mid = room.y + room.height / 2;
        let words = [
            (self.above, '\u{2191}', room.y, false),
            (self.below, '\u{2193}', room.bottom().saturating_sub(1), false),
            (self.right, '\u{2192}', mid, false),
            (self.left, '\u{2190}', mid, true),
        ];
        for (n, arrow, y, at_left) in words {
            if n == 0 {
                continue;
            }
            let words = if at_left { format!(" {arrow} {n} more") } else { format!("{arrow} {n} more ") };
            let width = words.chars().count() as u16;
            let x = if at_left { room.x } else { room.right().saturating_sub(width) };
            // Never over a circle: only where the canvas is empty, or a
            // wire runs.
            let open = (x..x + width).all(|cx| {
                let cell = Rect::new(cx, y, 1, 1);
                !cell.intersects(buf.area) || buf[(cx, y)].symbol().chars().all(|c| c == ' ' || ('\u{2500}'..='\u{257F}').contains(&c))
            });
            if open {
                put_str(buf, x, y, &words, theme::muted());
            }
        }
    }
}
