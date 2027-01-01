//! The frame's pictures ([`phosphor_tui::pixels`]) turned into what the
//! GPU draws: each shape a quad over the pixels it can touch, with the
//! shape's exact outline for the shader to cover smoothly.
//!
//! Only the arithmetic of pixels is here — a cell's size, a hair's width,
//! the circle a knob's box holds. Where a shape goes was worked out by the
//! terminal's own drawing.

use phosphor_tui::pixels::{Ink, Overlays, Shape, Span4};

use crate::colour;
use crate::grid::CellSize;
use crate::scene::{Quad, ARC, BOX, SEGMENT};

/// Device pixels, left, top, right, bottom.
type Px = [f32; 4];

/// Every picture's quads into `out`, in the order the pictures were made.
pub fn build(overlays: &Overlays, cell: CellSize, out: &mut Vec<Quad>) {
    out.clear();
    let pen = Pen { cell, hair: (cell.w as f32 / 8.0).max(1.0) };
    for overlay in &overlays.overlays {
        let a = overlay.area;
        let clip = pen.px([f32::from(a.x), f32::from(a.y), f32::from(a.x + a.w), f32::from(a.y + a.h)]);
        for shape in overlays.shapes_of(overlay) {
            pen.shape(shape, overlays, clip, out);
        }
    }
}

struct Pen {
    cell: CellSize,
    /// An eighth of a cell's width, the unit a shape's thicknesses are in.
    hair: f32,
}

fn rgba(ink: Ink) -> [u8; 4] {
    let [r, g, b] = colour::rgb(ink.colour, colour::DEFAULT_FG);
    [r, g, b, ink.alpha]
}

impl Pen {
    fn px(&self, at: Span4) -> Px {
        let (w, h) = (self.cell.w as f32, self.cell.h as f32);
        [at[0] * w, at[1] * h, at[2] * w, at[3] * h]
    }

    /// `hairs` in whole device pixels, never none: a line is crisp, and
    /// the thinnest is still there.
    fn width(&self, hairs: f32) -> f32 {
        (hairs * self.hair).round().max(1.0)
    }

    fn shape(&self, shape: &Shape, overlays: &Overlays, clip: Px, out: &mut Vec<Quad>) {
        match *shape {
            Shape::Box { at, inset, round, hollow, ink } => {
                let [x0, y0, x1, y1] = self.px(at);
                let i = inset * self.hair;
                let hollow = if hollow > 0.0 { self.width(hollow) } else { 0.0 };
                push(out, clip, [x0 + i, y0 + i, x1 - i, y1 - i], BOX, [round * self.hair, hollow], rgba(ink));
            }
            Shape::Line { at, width, ink } => {
                let [x0, y0, x1, y1] = self.px(at);
                let w = self.width(width);
                if x0 == x1 || y0 == y1 {
                    // Across or down: a box laid on whole pixels.
                    let snap = |c: f32| (c - w / 2.0).round();
                    let rect = if x0 == x1 {
                        let x = snap(x0);
                        [x, y0.min(y1), x + w, y0.max(y1)]
                    } else {
                        let y = snap(y0);
                        [x0.min(x1), y, x0.max(x1), y + w]
                    };
                    push(out, clip, rect, BOX, [0.0, 0.0], rgba(ink));
                } else {
                    let bounds = [x0.min(x1) - w, y0.min(y1) - w, x0.max(x1) + w, y0.max(y1) + w];
                    push_shaped(out, clip, bounds, [x0, y0, x1, y1], SEGMENT, [w, 0.0], rgba(ink));
                }
            }
            Shape::Arc { at, from, to, inset, width, ink } => {
                let (cx, cy, r) = self.circle(at);
                let w = self.width(width);
                let ring = r - inset * self.hair - w / 2.0;
                let bounds = [cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0];
                push_shaped(out, clip, bounds, [cx, cy, ring.max(0.0), w], ARC, [from, to], rgba(ink));
            }
            Shape::Spoke { at, angle, from, to, width, ink } => {
                let (cx, cy, r) = self.circle(at);
                let point = |f: f32| [cx + f * r * angle.cos(), cy - f * r * angle.sin()];
                let ([ax, ay], [bx, by], w) = (point(from), point(to), self.width(width));
                let bounds = [ax.min(bx) - w, ay.min(by) - w, ax.max(bx) + w, ay.max(by) + w];
                push_shaped(out, clip, bounds, [ax, ay, bx, by], SEGMENT, [w, 0.0], rgba(ink));
            }
            Shape::Dot { x, y, size, ink } => {
                let (cx, cy) = (x * self.cell.w as f32, y * self.cell.h as f32);
                let r = size * self.hair / 2.0;
                push(out, clip, [cx - r, cy - r, cx + r, cy + r], BOX, [r, 0.0], rgba(ink));
            }
            Shape::Wave { at, columns, ink } => {
                let [x0, y0, x1, y1] = self.px(at);
                let n = (columns[1] - columns[0]) as usize / 2;
                let step = (x1 - x0) / n.max(1) as f32;
                for (i, (top, bottom)) in overlays.columns(columns).enumerate() {
                    if bottom <= top {
                        continue;
                    }
                    // At least a pixel tall: a quiet stretch is a thread.
                    let (t, b) = (y0 + top * (y1 - y0), y0 + bottom * (y1 - y0));
                    let grow = ((1.0 - (b - t)) / 2.0).max(0.0);
                    let left = x0 + i as f32 * step;
                    push(out, clip, [left, t - grow, left + step, b + grow], BOX, [0.0, 0.0], rgba(ink));
                }
            }
        }
    }

    /// The largest circle the box `at` holds: its middle and radius.
    fn circle(&self, at: Span4) -> (f32, f32, f32) {
        let [x0, y0, x1, y1] = self.px(at);
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).min(y1 - y0) / 2.0)
    }
}

/// A box shape: its own outline is the shape.
fn push(out: &mut Vec<Quad>, clip: Px, rect: Px, mode: u32, params: [f32; 2], colour: [u8; 4]) {
    let bounds = [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 1.0, rect[3] + 1.0];
    push_shaped(out, clip, bounds, rect, mode, params, colour);
}

/// A quad over `bounds` — the pixels the shape can touch, a pixel more for
/// its soft edge, inside its picture's `clip` — carrying the `shape`.
fn push_shaped(out: &mut Vec<Quad>, clip: Px, bounds: Px, shape: Px, mode: u32, params: [f32; 2], colour: [u8; 4]) {
    let (x0, y0) = (bounds[0].max(clip[0]), bounds[1].max(clip[1]));
    let (x1, y1) = (bounds[2].min(clip[2]), bounds[3].min(clip[3]));
    if x1 <= x0 || y1 <= y0 || colour[3] == 0 {
        return;
    }
    out.push(Quad { pos: [x0, y0], size: [x1 - x0, y1 - y0], uv: params, colour, mode, shape });
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_tui::pixels::{Area, Overlay, Owned};
    use ratatui::style::Color;

    const CELL: CellSize = CellSize { w: 16, h: 36, baseline: 28 };

    fn frame(shapes: Vec<Shape>, values: Vec<f32>) -> Vec<Quad> {
        let area = Area { x: 0, y: 0, w: 10, h: 4 };
        let cells = vec![Owned { print: 0, takes: true, ground: None }; 40];
        let overlay = Overlay { area, cells: [0, 40], shapes: [0, shapes.len() as u32] };
        let overlays = Overlays { overlays: vec![overlay], cells, shapes, values, covers: Vec::new() };
        let mut out = Vec::new();
        build(&overlays, CELL, &mut out);
        out
    }

    const RED: Ink = Ink { colour: Color::Rgb(200, 0, 0), alpha: 255 };

    /// A box: its outline in pixels, inset by its hairs, and a pixel round
    /// it for the soft edge.
    #[test]
    fn a_box_is_its_outline_in_pixels() {
        let q = frame(vec![Shape::Box { at: [1.0, 1.0, 3.5, 2.0], inset: 1.0, round: 2.0, hollow: 0.0, ink: RED }], vec![]);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].mode, BOX);
        assert_eq!(q[0].shape, [18.0, 38.0, 54.0, 70.0]);
        assert_eq!(q[0].pos, [17.0, 37.0]);
        assert_eq!(q[0].uv, [4.0, 0.0], "rounded by two hairs");
        assert_eq!(q[0].colour, [200, 0, 0, 255]);
    }

    /// A line straight down is laid on whole pixels, its width whole too;
    /// a slanting one is a segment for the shader.
    #[test]
    fn a_grid_line_is_crisp_and_a_slant_is_smooth() {
        let q = frame(vec![Shape::Line { at: [2.3, 0.0, 2.3, 4.0], width: 1.0, ink: RED }], vec![]);
        assert_eq!(q[0].shape, [36.0, 0.0, 38.0, 144.0]);
        let q = frame(vec![Shape::Line { at: [0.0, 0.0, 2.0, 1.0], width: 1.0, ink: RED }], vec![]);
        assert_eq!((q[0].mode, q[0].shape, q[0].uv), (SEGMENT, [0.0, 0.0, 32.0, 36.0], [2.0, 0.0]));
    }

    /// A knob's arc: the largest circle its box holds, the ring inset from
    /// the edge by half its width and the inset.
    #[test]
    fn an_arc_fits_its_box() {
        let q = frame(vec![Shape::Arc { at: [0.0, 0.0, 6.0, 3.0], from: 3.9, to: -0.8, inset: 1.0, width: 3.0, ink: RED }], vec![]);
        assert_eq!(q[0].mode, ARC);
        let [cx, cy, r, w] = q[0].shape;
        assert_eq!((cx, cy), (48.0, 54.0));
        assert_eq!(w, 6.0);
        assert_eq!(r, 48.0 - 2.0 - 3.0);
        assert_eq!(q[0].uv, [3.9, -0.8]);
    }

    /// A dot is a box round to its middle, its size in hairs.
    #[test]
    fn a_dot_is_round() {
        let q = frame(vec![Shape::Dot { x: 1.0, y: 0.5, size: 3.0, ink: RED }], vec![]);
        assert_eq!((q[0].mode, q[0].shape, q[0].uv), (BOX, [13.0, 15.0, 19.0, 21.0], [3.0, 0.0]));
    }

    /// A waveform is a column a pixel wide each, at least a pixel tall,
    /// the silent ones left out; nothing spills past the picture's area.
    #[test]
    fn a_wave_is_a_column_a_pixel() {
        let values = vec![0.25, 0.75, 0.5, 0.5, 0.5, 0.501];
        let q = frame(vec![Shape::Wave { at: [0.0, 0.0, 3.0 / 16.0, 1.0], columns: [0, 6], ink: RED }], values);
        assert_eq!(q.len(), 2, "the silent column is not drawn");
        assert_eq!(q[0].shape, [0.0, 9.0, 1.0, 27.0]);
        assert!(q[1].shape[3] - q[1].shape[1] >= 1.0, "a thread is a pixel tall");
        let q = frame(vec![Shape::Box { at: [9.0, 3.0, 12.0, 5.0], inset: 0.0, round: 0.0, hollow: 0.0, ink: RED }], vec![]);
        assert_eq!(q[0].pos[0] + q[0].size[0], 160.0, "clipped to the picture's cells");
        assert_eq!(q[0].pos[1] + q[0].size[1], 144.0);
    }
}
