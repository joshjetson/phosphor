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

    if rows >= 3 {
        for s in [-12, -7, -5, 0, 5, 7, 12] {
            let text = if s > 0 { format!("+{s}") } else { s.to_string() };
            let x = column(area, f64::from(s)).saturating_sub(text.len() as u16 / 2).max(area.x);
            let x = x.min(area.right().saturating_sub(text.len() as u16));
            put_str(buf, x, area.y + 2, &text, theme::dim());
        }
    }
}
