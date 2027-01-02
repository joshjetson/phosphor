//! A knob's travel bar (`params::bar`: `▇` to the setting, `░` past it, a
//! `▒` where an LFO has the control now) as a real slim slider, for a
//! window: a fine track, the part up to the setting filled and a small cap
//! at its end, the LFO's place a ring on the track.
//!
//! Read back from the cells the bar was drawn with, once its panel has
//! drawn them — the bars sit inside lines of words, so the cells are the
//! one place their columns are known — in the bar's own colours. What the
//! slider says is exactly what the cells say: filled to the same cell.
//! Nothing runs outside a window.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::pixels::{self, Ink, Pen, Shape, Takes};
use crate::theme::{self, lighten};

const FILLED: char = '\u{2587}';
const EMPTY: char = '\u{2591}';
const SWING: char = '\u{2592}';
const MARKS: &[char] = &[FILLED, EMPTY, SWING];

/// Every travel bar inside `area`, as sliders.
pub(crate) fn sliders(buf: &Buffer, area: Rect) {
    if !pixels::on() {
        return;
    }
    let area = area.intersection(buf.area);
    let of = |x: u16, y: u16| buf[(x, y)].symbol().chars().next().filter(|c| MARKS.contains(c));
    for y in area.top()..area.bottom() {
        let mut x = area.left();
        while x < area.right() {
            if of(x, y).is_none() {
                x += 1;
                continue;
            }
            let start = x;
            while x < area.right() && of(x, y).is_some() {
                x += 1;
            }
            // A bar is never one cell: a lone shade is someone else's mark.
            if x - start >= 2 {
                slider(buf, Rect::new(start, y, x - start, 1));
            }
        }
    }
}

/// One bar's cells as a slider.
fn slider(buf: &Buffer, run: Rect) {
    let cell = |x: u16| &buf[(x, run.y)];
    let filled = (run.left()..run.right()).filter(|&x| cell(x).symbol().starts_with(FILLED)).count() as f32;
    let swing = (run.left()..run.right()).find(|&x| cell(x).symbol().starts_with(SWING));
    let colour = (run.left()..run.right()).map(|x| cell(x).fg).find(|c| *c != Color::Reset).unwrap_or(theme::normal_val());
    let swing_colour = swing.map(|x| cell(x).fg).filter(|c| *c != Color::Reset).unwrap_or(colour);
    pixels::add(buf, run, Takes::Marks(MARKS), |pen| draw(pen, run, filled, swing.map(|x| (x, swing_colour)), colour));
}

fn draw(pen: &mut Pen, run: Rect, filled: f32, swing: Option<(u16, Color)>, colour: Color) {
    let (left, right, mid) = (f32::from(run.x) + 0.15, f32::from(run.right()) - 0.15, f32::from(run.y) + 0.5);
    pen.shape(Shape::Line { at: [left, mid, right, mid], width: 1.0, ink: Ink::solid(lighten(theme::bg_val(), 22)) });
    if filled > 0.0 {
        let end = (f32::from(run.x) + filled).min(right);
        pen.shape(Shape::Box { at: [left, mid - 0.09, end, mid + 0.09], inset: 0.0, round: 2.0, hollow: 0.0, ink: Ink::solid(colour) });
        pen.shape(Shape::Box { at: [end - 0.22, mid - 0.3, end + 0.08, mid + 0.3], inset: 0.0, round: 2.0, hollow: 0.0, ink: Ink::solid(lighten(colour, 25)) });
    }
    if let Some((x, ink)) = swing {
        let at = f32::from(x) + 0.5;
        pen.shape(Shape::Arc { at: [at - 0.4, mid - 0.4, at + 0.4, mid + 0.4], from: 0.0, to: -std::f32::consts::TAU, inset: 0.0, width: 1.5, ink: Ink::solid(ink) });
    }
}
