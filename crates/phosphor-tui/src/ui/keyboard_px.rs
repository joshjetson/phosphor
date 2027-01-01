//! A drawn keyboard in full resolution, for a window: each white key a
//! little rounded key lit from above with the ground showing between two,
//! each black key a shaded block over its whites' shoulders — in the very
//! places and colours [`Shape::draw`] painted the cells, from the same
//! geometry. A glyph on a key (a finger, a layer count) is a symbol these
//! leave alone, drawn over the key as in the terminal.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::keyboard::{has_black_after, KeyPaint, Shape, MARGIN};
use crate::pixels::{self, Ink, Takes};
use crate::theme::{self, lighten};

/// The picture of the keys `shape` drew into `area` from `lo` to `hi`,
/// `paint` answering each key as it did for the cells.
pub(super) fn picture(buf: &Buffer, area: Rect, shape: Shape, (lo, hi): (u8, u8), paint: impl Fn(u8) -> KeyPaint) {
    pixels::add(buf, area, Takes::Braille, |pen| {
        let bg = theme::bg_val();
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                pen.ground(x, y, bg);
            }
        }
        let (left, top) = (f32::from(area.x) + MARGIN as f32, f32::from(area.y));
        let right = f32::from(area.right());
        let (tall, black_tall) = (shape.rows.min(usize::from(area.height)) as f32, shape.black_rows as f32);
        let key = |x: f32, w: f32, rows: f32| [x, top, (x + w).min(right), top + rows];
        let whites: Vec<u8> = shape.whites(lo, hi, usize::from(area.width)).collect();
        for (i, &white) in whites.iter().enumerate() {
            let x = left + (i * shape.key_w) as f32;
            let colour = paint(white).white_bg(shape);
            // A hair of ground either side, so the keys read as keys.
            let at = key(x + 0.08, shape.key_w as f32 - 0.16, tall - 0.06);
            pen.shape(pixels::Shape::Shade { at, round: 2.5, top: Ink::solid(lighten(colour, 24)), bottom: Ink::solid(lighten(colour, 6)) });
        }
        for (i, &white) in whites.iter().enumerate().filter(|&(_, &w)| has_black_after(w, hi)) {
            let x = left + (i * shape.key_w + shape.black_at) as f32;
            let colour = paint(white + 1).bg;
            let at = key(x - 0.1, shape.black_w as f32 + 0.2, black_tall.min(tall));
            pen.shape(pixels::Shape::Shade { at, round: 2.0, top: Ink::solid(colour), bottom: Ink::solid(lighten(colour, 14)) });
        }
    });
}
