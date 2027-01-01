//! An FM algorithm and a wavetable in full resolution, for a window: the
//! operators as rounded keys — carriers solid and lit, modulators a shade
//! back — joined by smooth lines, the carriers' lines gathered into the
//! output, the feedback a loop with its arrow; a table's frames as smooth
//! lines, the one playing bright over its body. Places come from the
//! drawing that made the cells.

use ratatui::layout::Rect;
use ratatui::style::Color;

use super::smooth::{body, plain_ground, span};
use crate::pixels::{Ink, Pen, Shape, Span4};
use crate::theme::{self, blend};

/// What the algorithm's cells were drawn from.
pub(crate) struct Algorithm {
    pub area: Rect,
    /// Each operator's cell: where its number is written.
    pub at: [(u16, u16); 6],
    pub carriers: [bool; 6],
    pub modulates: [[bool; 6]; 6],
    pub feedback: usize,
    pub selected: Option<usize>,
    pub ink: Color,
}

/// The middle of an operator's cell.
fn middle((x, y): (u16, u16)) -> (f32, f32) {
    (f32::from(x) + 0.5, f32::from(y) + 0.5)
}

pub(crate) fn algorithm(pen: &mut Pen, a: &Algorithm) {
    plain_ground(pen, a.area);
    let wire = Ink::solid(blend(theme::bg_val(), a.ink, 60));
    for (from, targets) in a.modulates.iter().enumerate() {
        for (to, &on) in targets.iter().enumerate() {
            if on && from != to {
                let ((ax, ay), (bx, by)) = (middle(a.at[from]), middle(a.at[to]));
                pen.shape(Shape::Line { at: [ax, ay, bx, by], width: 1.5, ink: wire });
            }
        }
    }
    // The carriers' lines down into one output along the bottom.
    let out_y = f32::from(a.area.bottom()) - 0.5;
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for op in (0..6).filter(|&op| a.carriers[op]) {
        let (x, y) = middle(a.at[op]);
        (lo, hi) = (lo.min(x), hi.max(x));
        pen.shape(Shape::Line { at: [x, y.min(out_y), x, out_y], width: 1.5, ink: wire });
    }
    if lo <= hi {
        pen.shape(Shape::Line { at: [lo - 0.5, out_y, hi + 0.5, out_y], width: 2.0, ink: Ink::solid(a.ink) });
    }
    let accent = theme::glow().accent;
    for op in 0..6 {
        let (x, y) = (f32::from(a.at[op].0), f32::from(a.at[op].1));
        // Wider than the number's cell on every side, so the cell's own
        // square is under the key, never beside it.
        let key: Span4 = [x - 1.0, y - 0.25, x + 2.0, y + 1.25];
        let lit = a.selected == Some(op);
        let fill = match (lit, a.carriers[op]) {
            (true, _) => accent,
            (false, true) => a.ink,
            (false, false) => blend(theme::bg_val(), a.ink, 60),
        };
        if a.carriers[op] || lit {
            pen.shape(Shape::Glow { at: key, soft: 6.0, ink: Ink::faded(fill, 70) });
        }
        pen.shape(Shape::Box { at: key, inset: 0.0, round: 4.0, hollow: 0.0, ink: Ink::solid(fill) });
        pen.shape(Shape::Box { at: key, inset: 0.0, round: 4.0, hollow: 1.0, ink: Ink::solid(theme::lighten(fill, 30)) });
        if op == a.feedback {
            // The loop off the key's right side and back, its arrow home.
            let ring = [x + 2.0, y - 0.3, x + 4.2, y + 1.3];
            let (from, to) = (150f32.to_radians(), (-150f32).to_radians());
            pen.shape(Shape::Arc { at: ring, from, to, inset: 0.0, width: 1.5, ink: Ink::solid(accent) });
            pen.shape(Shape::Arc { at: ring, from: to, to, inset: 0.0, width: 4.0, ink: Ink::solid(accent) });
        }
    }
}

/// One frame of a table: its points (−1..1) in the box `at`, as the
/// braille draws them, a little short of the frame.
pub(crate) fn frame(pen: &mut Pen, at: Span4, points: &[f32], ink: Ink, width: f32, filled: bool) {
    let heights = pen.points(points.iter().map(|&v| 0.5 - 0.46 * v));
    if filled {
        let (top, bottom) = body(ink.colour, 70);
        // About its middle line, as a wave swings.
        pen.shape(Shape::Fill { at, points: heights, base: 0.5, top, bottom });
    }
    pen.shape(Shape::Curve { at, points: heights, width, ink });
}

/// The ground a table's picture stands on.
pub(crate) fn table_ground(pen: &mut Pen, area: Rect) {
    plain_ground(pen, area);
    let mid = f32::from(area.y) + f32::from(area.height) / 2.0;
    let at = span(area);
    pen.shape(Shape::Line { at: [at[0], mid, at[2], mid], width: 1.0, ink: Ink::solid(theme::grid_minor()) });
}
