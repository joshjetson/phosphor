//! Level meters in eighth blocks, with a peak tick and a clip light, and
//! the thin fader that sits beside one in a track header.
//!
//! A meter fills in eighths of a cell, so a twelve-cell meter has ninety-six
//! steps. Its gradient only brightens where the level is: the quiet end is
//! the theme's green sunk into the background, so the eye goes to the top of
//! the bar rather than to its whole length. A fader is drawn as a rail and a
//! handle, never as a filled bar, because the two sit next to each other and
//! a control that looks like a meter is a control nobody reaches for.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use super::put_char as put;
use crate::theme::{self, blend, lighten};

/// The bottom of the scale. The meter is linear in decibels from here to
/// 0 dBFS, which puts −12 dB three quarters of the way up and −3 dB at
/// the start of the last sixteenth.
pub(crate) const FLOOR_DB: f32 = -48.0;

/// Where the gradient turns from quiet to loud, and from loud to hot, as
/// fractions of the scale: −12 dB and −3 dB.
const LOUD_AT: f32 = 0.75;
const HOT_AT: f32 = 0.9375;

const LEFT_EIGHTHS: [char; 9] = [' ', '\u{258F}', '\u{258E}', '\u{258D}', '\u{258C}', '\u{258B}', '\u{258A}', '\u{2589}', '\u{2588}'];
// The vertical meter is the track headers' and the master's, drawn as the
// main screen is rebuilt; tested on its own until then.
#[allow(dead_code)]
const LOWER_EIGHTHS: [char; 9] = [' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];

/// A level in dBFS as a place on the meter, 0 at the floor, 1 at 0 dBFS.
#[must_use]
pub(crate) fn db_pos(db: f32) -> f32 {
    if db.is_nan() {
        return 0.0;
    }
    ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
}

/// The meter's colour at a place along it: the theme's quiet colour rising
/// out of the background, then loud, then hot.
#[must_use]
pub(crate) fn meter_color(pos: f32) -> Color {
    let g = theme::glow();
    let pct = |f: f32| (f.clamp(0.0, 1.0) * 100.0) as u16;
    if pos < LOUD_AT {
        let sunk = blend(theme::bg_val(), g.meter_lo, 35);
        blend(sunk, g.meter_lo, pct(pos / LOUD_AT))
    } else if pos < HOT_AT {
        blend(g.meter_lo, g.meter_mid, pct((pos - LOUD_AT) / (HOT_AT - LOUD_AT)))
    } else {
        blend(g.meter_mid, g.meter_hot, pct((pos - HOT_AT) / (1.0 - HOT_AT)))
    }
}

/// What a meter shows: the level now, the held peak, and whether it has
/// clipped since the light was last cleared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Level {
    pub db: f32,
    pub peak_db: f32,
    pub clipped: bool,
}

/// How many eighths of cell `i` a fill of `eighths` covers.
fn eighths_in(fill: f32, i: u16) -> usize {
    (fill - f32::from(i) * 8.0).clamp(0.0, 8.0) as usize
}

/// The cell a held peak sits in, on a meter `len` cells long, or `None`
/// when there is no peak worth marking.
fn peak_cell(peak_db: f32, len: u16) -> Option<u16> {
    (peak_db > FLOOR_DB + 1.0).then(|| ((db_pos(peak_db) * f32::from(len)) as u16).min(len - 1))
}

/// A horizontal meter `w` cells long, left to right. The clip light takes
/// the last cell when it is on.
pub(crate) fn meter_h(buf: &mut Buffer, x: u16, y: u16, w: u16, level: Level, bg: Color) {
    if w == 0 {
        return;
    }
    let g = theme::glow();
    let fill = db_pos(level.db) * f32::from(w) * 8.0;
    let peak = peak_cell(level.peak_db, w);
    for i in 0..w {
        let n = eighths_in(fill, i);
        let (ch, fg) = if n > 0 {
            (LEFT_EIGHTHS[n], meter_color((f32::from(i) + 0.5) / f32::from(w)))
        } else if Some(i) == peak {
            ('\u{2595}', g.peak)
        } else {
            ('\u{00B7}', lighten(bg, 10))
        };
        put(buf, x + i, y, ch, Style::default().fg(fg).bg(bg));
    }
    if level.clipped {
        put(buf, x + w - 1, y, '\u{25CF}', Style::default().fg(g.clip).bg(bg).add_modifier(Modifier::BOLD));
    }
}

/// A vertical meter `h` rows tall, bottom up. The clip light takes the top
/// row when it is on.
#[allow(dead_code)]
pub(crate) fn meter_v(buf: &mut Buffer, x: u16, y: u16, h: u16, level: Level, bg: Color) {
    if h == 0 {
        return;
    }
    let g = theme::glow();
    let fill = db_pos(level.db) * f32::from(h) * 8.0;
    let peak = peak_cell(level.peak_db, h);
    for i in 0..h {
        let n = eighths_in(fill, i);
        let (ch, fg) = if n > 0 {
            (LOWER_EIGHTHS[n], meter_color((f32::from(i) + 0.5) / f32::from(h)))
        } else if Some(i) == peak {
            ('\u{2594}', g.peak)
        } else {
            (' ', bg)
        };
        put(buf, x, y + h - 1 - i, ch, Style::default().fg(fg).bg(bg));
    }
    if level.clipped {
        put(buf, x, y, '\u{25CF}', Style::default().fg(g.clip).bg(bg).add_modifier(Modifier::BOLD));
    }
}

/// A fader `w` cells long at `v` (0..1): a rail lit in `fg` up to a handle.
pub(crate) fn fader(buf: &mut Buffer, x: u16, y: u16, w: u16, v: f32, fg: Color, bg: Color) {
    if w == 0 {
        return;
    }
    let at = (v.clamp(0.0, 1.0) * f32::from(w - 1)).round() as u16;
    for i in 0..w {
        let (ch, f) = match i.cmp(&at) {
            std::cmp::Ordering::Less => ('\u{2501}', fg),
            std::cmp::Ordering::Equal => ('\u{25CF}', theme::glow().accent),
            std::cmp::Ordering::Greater => ('\u{2500}', lighten(bg, 12)),
        };
        put(buf, x + i, y, ch, Style::default().fg(f).bg(bg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_string()).collect()
    }

    /// Eighths: a level halfway along a two-cell meter fills one cell.
    #[test]
    fn a_meter_fills_in_eighths() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 1));
        meter_h(&mut buf, 0, 0, 2, Level { db: FLOOR_DB / 2.0, peak_db: FLOOR_DB, clipped: false }, Color::Rgb(0, 0, 0));
        assert_eq!(row(&buf, 0), "\u{2588}\u{00B7}");
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 1));
        meter_h(&mut buf, 0, 0, 1, Level { db: FLOOR_DB * 5.0 / 8.0, peak_db: FLOOR_DB, clipped: false }, Color::Rgb(0, 0, 0));
        assert_eq!(row(&buf, 0), "\u{258D}");
    }

    /// The held peak is marked above the level, and the clip light holds
    /// the far end.
    #[test]
    fn peak_tick_and_clip_light() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 1));
        meter_h(&mut buf, 0, 0, 8, Level { db: -42.0, peak_db: -18.0, clipped: true }, Color::Rgb(0, 0, 0));
        let r = row(&buf, 0);
        assert!(r.contains('\u{2595}'), "{r}");
        assert!(r.ends_with('\u{25CF}'), "{r}");
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 4));
        meter_v(&mut buf, 0, 0, 4, Level { db: 0.0, peak_db: 0.0, clipped: false }, Color::Rgb(0, 0, 0));
        assert!((0..4).all(|y| buf[(0, y)].symbol() == "\u{2588}"));
    }

    /// The gradient's three colours are where the scale says, in every
    /// theme; nothing is lost to a NaN.
    #[test]
    fn the_gradient_lands_on_the_theme_roles() {
        let g = theme::glow();
        assert_eq!(meter_color(LOUD_AT), g.meter_lo);
        assert_eq!(meter_color(1.0), g.meter_hot);
        assert_eq!(db_pos(f32::NAN), 0.0);
        assert_eq!(db_pos(6.0), 1.0);
    }

    /// The handle sits at the value, at both ends too, and a zero-width
    /// fader draws nothing rather than panicking.
    #[test]
    fn the_fader_handle_is_where_the_value_is() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 5, 1));
        fader(&mut buf, 0, 0, 5, 0.5, Color::Rgb(9, 9, 9), Color::Rgb(0, 0, 0));
        assert_eq!(row(&buf, 0), "\u{2501}\u{2501}\u{25CF}\u{2500}\u{2500}");
        fader(&mut buf, 0, 0, 5, 1.0, Color::Rgb(9, 9, 9), Color::Rgb(0, 0, 0));
        assert!(row(&buf, 0).ends_with('\u{25CF}'));
        fader(&mut buf, 0, 0, 0, 0.5, Color::Rgb(9, 9, 9), Color::Rgb(0, 0, 0));
    }
}
