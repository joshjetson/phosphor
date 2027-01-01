//! A wavetable, drawn from its own points: in a tall area its frames stacked
//! back to front, each a step further up and to the right, the frame the
//! position plays bright at its place among them; in a short one, the frame
//! being played alone, filling the area.
//!
//! The points are the table's own cycles, the in-between frame blended as
//! the voice blends it (`phosphor_dsp::wavetable::pictures`), so what is
//! drawn is what is heard.

use phosphor_dsp::wavetable::pictures::{blended_points, frame_points};
use phosphor_plugin::wavetable::Wavetable;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::too_small;
use crate::theme::{self, blend};
use crate::ui::kit::plot::Dots;

/// Rows from which the frames are stacked; below, the one frame is drawn.
pub(crate) const STACK_ROWS: u16 = 12;

/// The most frames a stack draws, spread evenly across the table.
const STACK_FRAMES: usize = 16;

/// `table` at `position` (0..1) in `area`; `hot` lights it as the picture
/// the cursor's control changes.
pub(crate) fn table(buf: &mut Buffer, area: Rect, table: &Wavetable, position: f32, ink: Color, hot: bool) {
    if too_small(area, 4, 2) {
        return;
    }
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let lit = if hot { theme::glow().accent } else { ink };
    let bright = Style::default().fg(lit);
    let stacked = area.height >= STACK_ROWS && table.frames() > 1;
    if stacked {
        stack(&mut dots, table, position, bright, Style::default().fg(blend(theme::bg_val(), ink, 35)));
    } else {
        let (w, h) = (dots.dw(), dots.dh());
        let points = blended_points(table, position, w);
        draw(&mut dots, &points, (0, 0), (w, h), bright, 2);
    }
    dots.blit(buf, area.x, area.y);
    crate::pixels::add(buf, area, crate::pixels::Takes::Plot, |pen| smooth(pen, area, table, position, lit, ink, stacked));
}

/// The table in full resolution: the same frames in the same places, each
/// a smooth line a point a device pixel or two, the farther ones fainter,
/// the one playing bright over its body.
fn smooth(pen: &mut crate::pixels::Pen, area: Rect, table: &Wavetable, position: f32, lit: Color, ink: Color, stacked: bool) {
    use crate::pixels::Ink;
    use super::smooth_fm::{frame, table_ground};
    let at = super::smooth::span(area);
    let n = (f32::from(area.width) * crate::pixels::columns_per_cell() as f32 / 2.0) as usize;
    if !stacked {
        table_ground(pen, area);
        frame(pen, at, &blended_points(table, position, n.max(2)), Ink::solid(lit), 2.0, true);
        return;
    }
    super::smooth::plain_ground(pen, area);
    let layers = table.frames().min(STACK_FRAMES);
    let (w, h) = (at[2] - at[0], at[3] - at[1]);
    let (shift_x, shift_y) = (w / 3.0, h / 3.0);
    let size = (w - shift_x, h - shift_y);
    let count = (n as f32 * size.0 / w).max(2.0) as usize;
    let box_at = |depth: f32| {
        let t = depth / (layers - 1) as f32;
        let (x, y) = (at[0] + t * shift_x, at[3] - size.1 - t * shift_y);
        [x, y, x + size.0, y + size.1]
    };
    for layer in (0..layers).rev() {
        let f = layer * (table.frames() - 1) / (layers - 1);
        // Farther back, fainter: depth reads without a single word.
        let fade = 150 - (100 * layer / layers.max(1)) as u8;
        frame(pen, box_at(layer as f32), &frame_points(table, f, count), Ink::faded(ink, fade), 1.0, false);
    }
    let depth = position.clamp(0.0, 1.0) * (layers - 1) as f32;
    frame(pen, box_at(depth), &blended_points(table, position, count), Ink::solid(lit), 2.0, true);
}

/// The stack: a third of the width and of the height given to the shift
/// from the front frame (bottom left) to the back one (top right).
fn stack(dots: &mut Dots, table: &Wavetable, position: f32, bright: Style, dim: Style) {
    let (w, h) = (dots.dw(), dots.dh());
    let layers = table.frames().min(STACK_FRAMES);
    let (shift_x, shift_y) = (w / 3, h / 3);
    let size = (w - shift_x, h - shift_y);
    let corner = |depth: f32| {
        let at = depth / (layers - 1) as f32;
        ((at * shift_x as f32) as usize, h - size.1 - (at * shift_y as f32) as usize)
    };
    // Back to front, so a nearer frame is drawn over a farther one.
    for layer in (0..layers).rev() {
        let frame = layer * (table.frames() - 1) / (layers - 1);
        draw(dots, &frame_points(table, frame, size.0), corner(layer as f32), size, dim, 1);
    }
    let points = blended_points(table, position, size.0);
    draw(dots, &points, corner(position.clamp(0.0, 1.0) * (layers - 1) as f32), size, bright, 2);
}

/// One frame's points (−1..1) as a curve in the box at `corner` (dots from
/// the top left) of `size`.
fn draw(dots: &mut Dots, points: &[f32], corner: (usize, usize), size: (usize, usize), ink: Style, strength: u8) {
    let ys: Vec<Option<f32>> = std::iter::repeat_n(None, corner.0)
        .chain(points.iter().map(|&v| Some(corner.1 as f32 + (0.5 - 0.46 * v) * (size.1 - 1) as f32)))
        .collect();
    dots.curve(&ys, ink, strength);
}
