//! The meters and faders in full resolution, for a window: the same levels
//! on the same scales as [`super::meter`]'s eighth blocks, as smooth bars a
//! pixel at a time, the held peak a thin tick where it really is, and a
//! fader's cap where its value really is rather than on the nearest row.
//!
//! Every colour and place comes from `meter`'s own arithmetic; only the
//! shapes are new. The clip light and a flat fader's handle are symbols
//! these leave alone, drawn over the bar as they are in the terminal.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use super::meter::{db_pos, meter_color, ruler_db, ruler_pos, tall_color, Level, FLOOR_DB};
use crate::pixels::{self, Ink, Pen, Shape, Takes};
use crate::theme::lighten;

/// Bands of colour to a cell along a bar: the gradient's steps.
const BANDS: f32 = 4.0;

/// A straight line from `(x0, y0)` to `(x1, y1)` in cells.
fn line(pen: &mut Pen, at: [f32; 4], width: f32, colour: Color) {
    pen.shape(Shape::Line { at, width, ink: Ink::solid(colour) });
}

fn bar(pen: &mut Pen, at: [f32; 4], colour: Color) {
    pen.shape(Shape::Box { at, inset: 0.0, round: 0.0, hollow: 0.0, ink: Ink::solid(colour) });
}

/// [`super::meter::meter_h`]'s picture: filled left to right to the level,
/// coloured by place along it, the peak a tick past the level.
pub(super) fn meter_h(buf: &Buffer, x: u16, y: u16, w: u16, level: Level, bg: Color) {
    pixels::add(buf, Rect::new(x, y, w, 1), Takes::Ink, |pen| {
        let (left, top, len) = (f32::from(x), f32::from(y), f32::from(w));
        // The clip light keeps the last cell.
        let room = if level.clipped { len - 1.0 } else { len };
        let reach = (db_pos(level.db) * len).min(room);
        line(pen, [left + reach, top + 0.5, left + room, top + 0.5], 1.0, lighten(bg, 10));
        // Each band reaches to the level's end, over the one before it: no
        // soft seam between two bands' edges.
        let mut from = 0.0;
        while from < reach {
            let centre = (from + 0.5 / BANDS) / len;
            bar(pen, [left + from, top + 0.2, left + reach, top + 0.8], meter_color(centre));
            from += 1.0 / BANDS;
        }
        if level.peak_db > FLOOR_DB + 1.0 {
            let at = (db_pos(level.peak_db) * len).min(room - 0.05);
            if at > reach {
                line(pen, [left + at, top + 0.15, left + at, top + 0.85], 2.0, crate::theme::glow().peak);
            }
        }
    });
}

/// [`super::meter::meter_v`]'s picture: a column filled from the bottom on
/// the shared ruler, a hairline where it is unlit, the peak a bright bar.
pub(super) fn meter_v(buf: &Buffer, (x, y): (u16, u16), (w, h): (u16, u16), level: Level, bg: Color) {
    pixels::add(buf, Rect::new(x, y, w, h), Takes::Ink, |pen| {
        let (left, top, tall) = (f32::from(x), f32::from(y), f32::from(h));
        let (x0, x1) = (left + 0.12, left + f32::from(w) - 0.12);
        let fill = if level.db < FLOOR_DB { 0.0 } else { ruler_pos(level.db) * tall };
        let bottom = top + tall;
        let mid = left + f32::from(w / 2) + 0.5;
        line(pen, [mid, top, mid, bottom - fill], 1.0, lighten(bg, 14));
        // As the flat meter's: each band up to the level, over the last.
        let mut from = 0.0;
        while from < fill {
            let centre = (from + 0.5 / BANDS) / tall;
            bar(pen, [x0, bottom - fill, x1, bottom - from], tall_color(ruler_db(centre)));
            from += 1.0 / BANDS;
        }
        if level.peak_db > FLOOR_DB + 1.0 {
            let at = bottom - ruler_pos(level.peak_db) * tall;
            line(pen, [x0, at, x1, at], 2.0, lighten(tall_color(level.peak_db), 25));
        }
    });
}

/// [`super::meter::fader_v`]'s picture: the rail, lit below the cap, and
/// the cap itself at the value — between rows where it is between them.
pub(super) fn fader_v(buf: &Buffer, (x, y): (u16, u16), (w, h): (u16, u16), pos: f32, (fg, cap): (Color, Color), bg: Color) {
    pixels::add(buf, Rect::new(x, y, w, h), Takes::Ink, |pen| {
        let (left, top, tall) = (f32::from(x), f32::from(y), f32::from(h));
        let at = cap_at(y, h, pos);
        let mid = left + f32::from(w / 2) + 0.5;
        line(pen, [mid, top, mid, at], 1.0, lighten(bg, 16));
        line(pen, [mid, at, mid, top + tall], 2.0, fg);
        let (x0, x1) = (left, left + f32::from(w));
        pen.shape(Shape::Box { at: [x0, at - 0.38, x1, at + 0.38], inset: 1.0, round: 2.0, hollow: 0.0, ink: Ink::solid(cap) });
        line(pen, [x0 + 0.3, at, x1 - 0.3, at], 1.0, bg);
    });
}

/// Where a tall fader `h` rows from `y` has its cap's middle at `pos`, in
/// cells: between rows where the value is between them.
fn cap_at(y: u16, h: u16, pos: f32) -> f32 {
    let (top, tall) = (f32::from(y), f32::from(h));
    (top + (1.0 - pos.clamp(0.0, 1.0)) * tall).clamp(top + 0.4, top + tall - 0.4)
}

/// [`super::meter::fader_notch`]'s picture: the notch in column `x`,
/// pointing at the cap where the picture puts it.
pub(super) fn notch(buf: &Buffer, x: u16, (y, h): (u16, u16), pos: f32, colour: Color) {
    pixels::add(buf, Rect::new(x, y, 1, h), Takes::Marks(&['\u{25C2}']), |pen| {
        let (left, at) = (f32::from(x), cap_at(y, h, pos));
        let tip = left + 0.2;
        for dy in [-0.16, 0.16] {
            line(pen, [tip, at, left + 0.7, at + dy], 2.0, colour);
        }
    });
}

/// [`super::meter::rail`]'s picture: the rail either side of the handle,
/// which stays the terminal's dot.
pub(super) fn rail(buf: &Buffer, (x, y, w): (u16, u16, u16), handle: u16, sides: (Color, Color)) {
    pixels::add(buf, Rect::new(x, y, w, 1), Takes::Ink, |pen| {
        let (left, mid) = (f32::from(x), f32::from(y) + 0.5);
        let at = left + f32::from(handle) + 0.5;
        line(pen, [left, mid, at, mid], 2.0, sides.0);
        line(pen, [at, mid, left + f32::from(w), mid], 1.0, sides.1);
    });
}
