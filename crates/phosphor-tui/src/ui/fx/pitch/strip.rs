//! The pitch strip: thirteen semitones either side of the note on a ruler,
//! the note as it goes in, where the controls send it, and where the glide
//! has the pitch now, with the stretch still to travel drawn between.
//!
//! ```text
//!  | · · · · + · + · · · · | · · · · ▼ · + · · · · |
//!                          │─────●
//! -12       -7  -5         0        +5  +7        +12
//! ```
//!
//! One row (a chain tile) is the marks alone over a faint ruler.

use super::*;

use crate::ui::kit::{put_char, put_str};

/// The furthest the strip shows either way: thirteen semitones, as far as
/// the semitones and cents together reach.
const REACH: f64 = 13.0;

/// The column of `semitones` along `area`.
fn column(area: Rect, semitones: f64) -> u16 {
    let span = f64::from(area.width.saturating_sub(1));
    area.x + (((semitones.clamp(-REACH, REACH) + REACH) / (2.0 * REACH)) * span).round() as u16
}

/// The symbols the strip's ruler and marks are drawn with, which a window
/// draws in pixels; the numbers under them stay words.
const MARKS: &[char] = &['|', '+', '\u{00b7}', '\u{25BC}', '\u{25CF}', '\u{2500}', '\u{2502}'];

/// The strip in full resolution, for a window, at the columns the cells
/// use: the ruler a fine line with the octaves and the note tall, the
/// fourths and fifths shorter, the rest dots; where the pitch is going an
/// amber pointer on it; the glide still to travel a line below, from the
/// note's mark to where the pitch is now, lit.
fn smooth(pen: &mut crate::pixels::Pen, area: Rect, (ruler_y, marks_y): (u16, u16), (now, target): (f64, f64), ink: Color) {
    use crate::pixels::{Ink, Shape};
    use crate::ui::kit::pictures::smooth::light;
    let x = |semitones: f64| f32::from(column(area, semitones)) + 0.5;
    let (ruler, marks) = (f32::from(ruler_y) + 0.5, f32::from(marks_y) + 0.5);
    let faint = theme::dim_val();
    pen.shape(Shape::Line { at: [x(-12.0), ruler, x(12.0), ruler], width: 1.0, ink: Ink::faded(faint, 150) });
    for s in -12..=12 {
        let reach = match s {
            0 | 12 | -12 => 0.34,
            5 | 7 | -5 | -7 => 0.2,
            _ => 0.0,
        };
        let at = x(f64::from(s));
        if reach > 0.0 {
            pen.shape(Shape::Line { at: [at, ruler - reach, at, ruler + reach], width: 1.5, ink: Ink::solid(faint) });
        } else {
            pen.shape(Shape::Dot { x: at, y: ruler, size: 2.5, ink: Ink::solid(faint) });
        }
    }
    let muted = theme::muted().fg.unwrap_or(faint);
    pen.shape(Shape::Line { at: [x(0.0), marks - 0.4, x(0.0), marks + 0.4], width: 1.5, ink: Ink::solid(muted) });
    pen.shape(Shape::Line { at: [x(now.min(target)), marks, x(now.max(target)), marks], width: 2.0, ink: Ink::solid(ink) });
    let amber = theme::amber_bright_val();
    let goal = x(target);
    pen.shape(Shape::Glow { at: [goal, ruler, goal, ruler], soft: 6.0, ink: Ink::faded(amber, 90) });
    pen.shape(Shape::Line { at: [goal, ruler - 0.38, goal, ruler + 0.12], width: 3.0, ink: Ink::solid(amber) });
    light(pen, x(now), marks, theme::bright_val());
}

/// The strip on the panel, the ▼ over where the pitch is going a handle:
/// dragged across, the semitones follow it along the ruler's fixed scale.
pub(in crate::ui::fx) fn picture_held(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color, hits: &mut crate::ui::hit::HitMap) {
    use crate::ui::hit::{Control, Handle, Pull};
    picture(buf, area, slot, ink);
    if area.width < 8 || area.height == 0 {
        return;
    }
    let target = f64::from(at(&slot.params, PARAM_SEMI)) + f64::from(at(&slot.params, PARAM_CENTS)) / 100.0;
    let handle = Handle { across: Some(Pull::follow(Control::Fx(PARAM_SEMI))), up: None, wheel: None };
    crate::ui::hit::handles(hits, area, &[((column(area, target), area.y), handle)]);
}

/// The strip, at any size: a chain tile's one row or a panel's three.
pub(in crate::ui::fx) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color) {
    if area.width < 8 || area.height == 0 {
        return;
    }
    let params = &slot.params;
    let target = f64::from(at(params, PARAM_SEMI)) + f64::from(at(params, PARAM_CENTS)) / 100.0;
    let now = shift_now(slot);
    let rows = area.height.min(3);
    let (ruler_y, marks_y) = if rows >= 2 { (area.y, area.y + 1) } else { (area.y, area.y) };

    // The ruler: an octave each end, the note at the middle, the fourths and
    // fifths marked, every other semitone a dot.
    for s in -12..=12 {
        let ch = match s {
            0 | 12 | -12 => '|',
            5 | 7 | -5 | -7 => '+',
            _ => '\u{00b7}',
        };
        put_char(buf, column(area, f64::from(s)), ruler_y, ch, theme::dim());
    }

    // The glide still to travel, then the three marks: the note in, where
    // the pitch is now, where it is going.
    let (from, to) = (column(area, now.min(target)), column(area, now.max(target)));
    for x in from..=to {
        put_char(buf, x, marks_y, '\u{2500}', Style::default().fg(ink));
    }
    put_char(buf, column(area, 0.0), marks_y, '\u{2502}', theme::muted());
    // Where it is going sits on the ruler, over the mark it points at, so
    // the dot arriving under it never hides it.
    put_char(buf, column(area, target), ruler_y, '\u{25BC}', theme::amber_bright());
    put_char(buf, column(area, now), marks_y, '\u{25CF}', theme::bright().add_modifier(Modifier::BOLD));
    let marked = Rect { height: marks_y - ruler_y + 1, ..area };
    crate::pixels::add(buf, marked, crate::pixels::Takes::Marks(MARKS), |pen| smooth(pen, area, (ruler_y, marks_y), (now, target), ink));

    if rows >= 3 {
        for s in [-12, -7, -5, 0, 5, 7, 12] {
            let text = if s > 0 { format!("+{s}") } else { s.to_string() };
            let x = column(area, f64::from(s)).saturating_sub(text.len() as u16 / 2).max(area.x);
            let x = x.min(area.right().saturating_sub(text.len() as u16));
            put_str(buf, x, area.y + 2, &text, theme::dim());
        }
    }
}
