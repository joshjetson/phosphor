//! The frame's pictures ([`phosphor_tui::pixels`]) turned into what the
//! GPU draws: each shape a quad over the pixels it can touch, with the
//! shape's exact outline for the shader to cover smoothly.
//!
//! Only the arithmetic of pixels is here — a cell's size, a hair's width,
//! the circle a knob's box holds. Where a shape goes was worked out by the
//! terminal's own drawing.

use phosphor_tui::pixels::{Ink, Overlays, Shape, Span4, GAP};

use crate::colour;
use crate::grid::CellSize;
use crate::scene::{Quad, ARC, BOX, GLOW, GRADIENT, INK_LIGHT, ROD, SEGMENT, SLANT};

/// Device pixels, left, top, right, bottom.
type Px = [f32; 4];

/// Every picture's quads into `out`, in the order the pictures were made.
pub fn build(overlays: &Overlays, cell: CellSize, out: &mut Vec<Quad>) {
    out.clear();
    let pen = Pen { cell, hair: (cell.w as f32 / 8.0).max(1.0) };
    // The panels first, under everything drawn in them.
    let all = &overlays.overlays;
    for overlay in all.iter().filter(|o| o.under).chain(all.iter().filter(|o| !o.under)) {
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
            Shape::Curve { at, points, width, ink } => self.curve(self.px(at), overlays.points(points), width, rgba(ink), clip, out),
            Shape::Fill { at, points, base, top, bottom } => {
                self.fill(self.px(at), overlays.points(points), base, [rgba(top), rgba(bottom)], clip, out);
            }
            Shape::Glow { at, soft, ink } => {
                let [x0, y0, x1, y1] = self.px(at);
                let s = soft * self.hair;
                push_shaped(out, clip, [x0 - s, y0 - s, x1 + s, y1 + s], [x0, y0, x1, y1], GLOW, [s, 0.0], rgba(ink));
            }
            Shape::Shade { at, round, top, bottom } => {
                let rect = self.px(at);
                let bounds = [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 1.0, rect[3] + 1.0];
                push_two(out, clip, bounds, rect, GRADIENT, [round * self.hair, 0.0], [rgba(top), rgba(bottom)]);
            }
            Shape::Sweep { at, left, right } => {
                let rect = self.px(at);
                let bounds = [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 1.0, rect[3] + 1.0];
                push_two(out, clip, bounds, rect, GRADIENT, [0.0, 1.0], [rgba(left), rgba(right)]);
            }
            Shape::Disc { at, inset, top, bottom } => {
                let (cx, cy, r) = self.circle(at);
                let r = (r - inset * self.hair).max(0.0);
                let rect = [cx - r, cy - r, cx + r, cy + r];
                let bounds = [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 1.0, rect[3] + 1.0];
                push_two(out, clip, bounds, rect, GRADIENT, [r, 0.0], [rgba(top), rgba(bottom)]);
            }
            Shape::Slant { y, top, bottom, shade, round } => {
                let (w, h) = (self.cell.w as f32, self.cell.h as f32);
                let xs = [top[0] * w, top[1] * w, bottom[0] * w, bottom[1] * w];
                let (y0, y1) = (y[0] * h, y[1] * h);
                let bounds = [xs[0].min(xs[2]) - 1.0, y0 - 1.0, xs[1].max(xs[3]) + 1.0, y1 + 1.0];
                let mode = if round { ROD } else { SLANT };
                push_two(out, clip, bounds, xs, mode, [y0, y1], [rgba(shade[0]), rgba(shade[1])]);
            }
        }
    }

    /// A curve as round-ended segments from point to point: they meet
    /// without a seam, and a gap lifts the pen.
    fn curve(&self, [x0, y0, x1, y1]: Px, points: &[f32], width: f32, colour: [u8; 4], clip: Px, out: &mut Vec<Quad>) {
        let w = self.width(width);
        let step = (x1 - x0) / (points.len().max(2) - 1) as f32;
        let at = |i: usize| (points[i] > GAP).then(|| [x0 + i as f32 * step, y0 + points[i] * (y1 - y0)]);
        for i in 1..points.len() {
            let (Some([ax, ay]), Some([bx, by])) = (at(i - 1), at(i)) else { continue };
            let bounds = [ax.min(bx) - w, ay.min(by) - w, ax.max(bx) + w, ay.max(by) + w];
            push_shaped(out, clip, bounds, [ax, ay, bx, by], SEGMENT, [w, 0.0], colour);
        }
    }

    /// The ground between a curve and its base, a column at a time on whole
    /// pixels (so neighbours meet with no seam between them), each shaded
    /// as the whole box is: the curve's end takes the colour the box has
    /// that far from the base, the base's end the base's colour.
    fn fill(&self, [x0, y0, x1, y1]: Px, points: &[f32], base: f32, [top, bottom]: [[u8; 4]; 2], clip: Px, out: &mut Vec<Quad>) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let col = self.hair.round().max(1.0);
        let span = (x1 - x0).max(1.0);
        let reach = base.max(1.0 - base).max(1e-3);
        let by = y0 + base * (y1 - y0);
        let mut x = x0.round();
        while x < x1 {
            // The curve's height in the middle of this column.
            let f = ((x + col / 2.0 - x0) / span).clamp(0.0, 1.0) * (n - 1) as f32;
            let (i, k) = ((f.floor() as usize).min(n - 2), f.fract());
            let (a, b) = (points[i], points[i + 1]);
            let t = a + (b - a) * k;
            let ty = y0 + t * (y1 - y0);
            // A curve on its base has no body there: nothing to send.
            if a > GAP && b > GAP && (ty - by).abs() >= 0.25 {
                let lit = mix(bottom, top, (t - base).abs() / reach);
                let right = (x + col).min(x1.round());
                // Above the base the curve's end is the top; below it, the
                // bottom — a gradient runs top to bottom.
                let (rect, colours) = if ty <= by { ([x, ty, right, by], [lit, bottom]) } else { ([x, by, right, ty], [bottom, lit]) };
                push_two(out, clip, [rect[0], rect[1] - 1.0, rect[2], rect[3] + 1.0], rect, GRADIENT, [0.0, 0.0], colours);
            }
            x += col;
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
    push_two(out, clip, bounds, shape, mode, params, [colour, [0; 4]]);
}

/// [`push_shaped`] with a second colour, for a gradient.
fn push_two(out: &mut Vec<Quad>, clip: Px, bounds: Px, shape: Px, mode: u32, params: [f32; 2], [colour, colour2]: [[u8; 4]; 2]) {
    let (x0, y0) = (bounds[0].max(clip[0]), bounds[1].max(clip[1]));
    let (x1, y1) = (bounds[2].min(clip[2]), bounds[3].min(clip[3]));
    if x1 <= x0 || y1 <= y0 || (colour[3] == 0 && colour2[3] == 0) {
        return;
    }
    out.push(Quad { pos: [x0, y0], size: [x1 - x0, y1 - y0], uv: params, colour, mode, shape, colour2, emit: emit(mode) });
}

/// How much light a shape gives off for the glow: lines, rings and dots as
/// text does; a shaded body or a panel, which covers far more of the
/// screen, less, so the glow stays round the lines rather than fogging the
/// whole picture; a soft light, which is a glow already, a little less; a
/// slanted body between — the road under it too dim to give off anything,
/// a note or a beam on it glowing in its colour without fogging its lane.
fn emit(mode: u32) -> f32 {
    match mode {
        GRADIENT => 0.15,
        SLANT | ROD => 0.45,
        GLOW => 0.7,
        _ => INK_LIGHT,
    }
}

/// `a` to `b` by `t`, channel by channel.
fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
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
        let overlay = Overlay { area, cells: [0, 40], shapes: [0, shapes.len() as u32], under: false };
        let overlays = Overlays { overlays: vec![overlay], cells, shapes, values, ..Overlays::new() };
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

    /// A curve is a segment from each point to the next, a gap lifting the
    /// pen either side of it.
    #[test]
    fn a_curve_is_segments_and_a_gap_lifts_the_pen() {
        let curve = Shape::Curve { at: [0.0, 0.0, 4.0, 1.0], points: [0, 5], width: 2.0, ink: RED };
        let q = frame(vec![curve], vec![0.0, 0.5, GAP, 0.5, 1.0]);
        assert_eq!(q.len(), 2, "four joins, two of them across the gap");
        assert!(q.iter().all(|q| q.mode == SEGMENT && q.uv == [4.0, 0.0]));
        // From the first point (the top left) to the second, a quarter along.
        assert_eq!(q[0].shape, [0.0, 0.0, 16.0, 18.0]);
        assert_eq!(q[1].shape, [48.0, 18.0, 64.0, 36.0]);
    }

    /// A body is whole-pixel columns (two a hair here) from the curve down
    /// to its base, its top taking the colour the box has that high; one
    /// that crosses its base hangs from it below.
    #[test]
    fn a_body_is_columns_down_to_its_base() {
        let (top, bottom) = (Ink::faded(Color::Rgb(200, 0, 0), 200), Ink::faded(Color::Rgb(200, 0, 0), 0));
        let fill = |base: f32, values: Vec<f32>| frame(vec![Shape::Fill { at: [0.0, 0.0, 1.0, 1.0], points: [0, 2], base, top, bottom }], values);
        let q = fill(1.0, vec![0.5, 0.5]);
        assert_eq!(q.len(), 8, "sixteen pixels in columns of two");
        assert!(q.iter().all(|q| q.mode == GRADIENT && q.shape[1] == 18.0 && q.shape[3] == 36.0));
        assert!(q.windows(2).all(|w| w[0].shape[2] == w[1].shape[0]), "columns meet without a seam");
        assert_eq!(q[0].colour[3], 100, "half way up, half the strength");
        assert_eq!(q[0].colour2[3], 0);
        let q = fill(0.25, vec![0.75, 0.75]);
        assert_eq!((q[0].shape[1], q[0].shape[3]), (9.0, 27.0), "below its base, it hangs from it");
        assert_eq!((q[0].colour[3], q[0].colour2[3]), (0, 133));
        assert!(fill(0.5, vec![0.5, 0.5]).is_empty(), "on its base, nothing to draw");
    }

    /// A glow reaches its softness past its box; a shade, a sweep and a
    /// disc are gradients — down, across, and round.
    #[test]
    fn lights_and_shades_carry_their_colours() {
        let other = Ink::solid(Color::Rgb(0, 0, 200));
        let q = frame(vec![Shape::Glow { at: [2.0, 1.0, 2.0, 1.0], soft: 4.0, ink: RED }], vec![]);
        assert_eq!((q[0].mode, q[0].shape, q[0].uv), (GLOW, [32.0, 36.0, 32.0, 36.0], [8.0, 0.0]));
        assert_eq!((q[0].pos, q[0].size), ([24.0, 28.0], [16.0, 16.0]));
        let q = frame(vec![Shape::Shade { at: [0.0, 0.0, 1.0, 1.0], round: 2.0, top: RED, bottom: other }], vec![]);
        assert_eq!((q[0].mode, q[0].uv, q[0].colour2), (GRADIENT, [4.0, 0.0], [0, 0, 200, 255]));
        let q = frame(vec![Shape::Sweep { at: [0.0, 0.0, 1.0, 1.0], left: RED, right: other }], vec![]);
        assert_eq!(q[0].uv, [0.0, 1.0], "across");
        let q = frame(vec![Shape::Disc { at: [0.0, 0.0, 6.0, 3.0], inset: 1.0, top: RED, bottom: other }], vec![]);
        assert_eq!(q[0].shape, [48.0 - 46.0, 54.0 - 46.0, 48.0 + 46.0, 54.0 + 46.0]);
        assert_eq!(q[0].uv, [46.0, 0.0], "round all the way");
    }

    /// A slanted shape carries its top's and bottom's sides and heights in
    /// pixels, its quad over both with a pixel to spare; shaded down, or
    /// round across as a rod.
    #[test]
    fn a_slant_carries_its_sides_and_a_rod_is_round() {
        let other = Ink::solid(Color::Rgb(0, 0, 200));
        let slant = |round| Shape::Slant { y: [1.0, 3.0], top: [2.0, 3.0], bottom: [1.0, 5.0], shade: [RED, other], round };
        let q = frame(vec![slant(false)], vec![]);
        assert_eq!(q.len(), 1);
        assert_eq!((q[0].mode, q[0].shape, q[0].uv), (SLANT, [32.0, 48.0, 16.0, 80.0], [36.0, 108.0]));
        assert_eq!((q[0].pos, q[0].size), ([15.0, 35.0], [66.0, 74.0]));
        assert_eq!((q[0].colour, q[0].colour2), ([200, 0, 0, 255], [0, 0, 200, 255]));
        assert_eq!(frame(vec![slant(true)], vec![])[0].mode, ROD);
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
