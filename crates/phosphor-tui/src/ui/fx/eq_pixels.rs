//! The EQ's curve in full resolution, for a window: the gridlines where
//! the cells put them, the signal through the EQ behind everything while
//! it plays, the band's frequency a line down, the whole EQ a
//! smooth line with its body shaded toward 0 dB, the band under the cursor
//! lit over it, and each band's number on a rounded key at its place on
//! the curve. Everything is what `eq` worked out for the cells.

use ratatui::layout::Rect;

use crate::pixels::{Ink, Pen, Shape};
use crate::theme::{self, blend};
use crate::ui::kit::pictures::signal::{self, Behind};
use crate::ui::kit::pictures::smooth::{body, level_line, plain_ground, span, upright, x_of};

pub(super) struct EqPicture<'a> {
    pub plot: Rect,
    /// The gridlines' rows from the plot's top, and whether each is 0 dB.
    pub grid: &'a [(usize, bool)],
    /// The band under the cursor's frequency across, 0..1.
    pub cursor: Option<f64>,
    /// Where 0 dB is, 0..1 up.
    pub unity: f64,
    pub composite: &'a dyn Fn(f64) -> Option<f64>,
    pub solo: Option<&'a dyn Fn(f64) -> Option<f64>>,
    /// Each band's number's cell.
    pub handles: &'a [Handle],
    /// The signal through the EQ, behind the curve, while it plays.
    pub behind: Option<Behind<'a>>,
}

/// A band's number on the curve: its cell, whether it is the band under
/// the cursor, and whether it is switched on — an off band's key is a ring,
/// there to be found and picked, with nothing lit inside it.
pub(super) struct Handle {
    pub x: u16,
    pub y: u16,
    pub selected: bool,
    pub on: bool,
}

pub(super) fn picture(pen: &mut Pen, p: &EqPicture) {
    let at = span(p.plot);
    plain_ground(pen, p.plot);
    for &(row, zero) in p.grid {
        let y = f32::from(p.plot.y) + row as f32 + 0.5;
        let colour = if zero { theme::grid_major() } else { theme::grid_minor() };
        level_line(pen, at, y, !zero, colour);
    }
    if let Some(behind) = p.behind {
        signal::picture(pen, at, behind);
    }
    let lit = theme::amber_bright_val();
    if let Some(x) = p.cursor {
        upright(pen, at, x_of(at, x), 1.0, blend(theme::bg_val(), theme::amber_val(), 70));
    }
    let ink = theme::normal_val();
    let points = pen.sample(at, p.composite);
    let (top, bottom) = body(ink, 60);
    let base = (1.0 - p.unity) as f32;
    pen.shape(Shape::Fill { at, points, base, top, bottom });
    pen.shape(Shape::Curve { at, points, width: 2.0, ink: Ink::solid(ink) });
    if let Some(solo) = p.solo {
        let points = pen.sample(at, solo);
        let (top, bottom) = body(lit, 110);
        pen.shape(Shape::Fill { at, points, base, top, bottom });
        pen.shape(Shape::Curve { at, points, width: 3.0, ink: Ink::solid(lit) });
    }
    for handle in p.handles {
        let (x, y) = (f32::from(handle.x), f32::from(handle.y));
        // A key round the number's cell, wider than it every way, so the
        // cell's own square is under it.
        let key = [x - 0.45, y - 0.1, x + 1.45, y + 1.1];
        let fill = if handle.selected { lit } else if handle.on { ink } else { theme::dim_val() };
        if handle.selected && handle.on {
            pen.shape(Shape::Glow { at: key, soft: 8.0, ink: Ink::faded(lit, 110) });
        }
        let hollow = if handle.on { 0.0 } else { 1.5 };
        pen.shape(Shape::Box { at: key, inset: 0.0, round: 8.0, hollow, ink: Ink::solid(fill) });
    }
}
