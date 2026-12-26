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
    let bright = Style::default().fg(if hot { theme::glow().accent } else { ink });
    if area.height >= STACK_ROWS && table.frames() > 1 {
        stack(&mut dots, table, position, bright, Style::default().fg(blend(theme::bg_val(), ink, 35)));
    } else {
        let (w, h) = (dots.dw(), dots.dh());
        let points = blended_points(table, position, w);
        draw(&mut dots, &points, (0, 0), (w, h), bright, 2);
    }
    dots.blit(buf, area.x, area.y);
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
