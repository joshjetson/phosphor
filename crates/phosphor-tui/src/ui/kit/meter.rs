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
use ratatui::text::{Line, Span};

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
/// A send's amount as a bar `width` cells long, filled in eighths of a
/// cell so 12% and 15% look different, and never empty while the send is
/// open: one eighth at least, so an open send never reads as off. A `▒`
/// marks where an LFO has it now (`swing`, a fraction of the bar). The one
/// bar every send is drawn with — the sends block, a return's fed-by list,
/// a track row's send cells — and the master page's level.
#[must_use]
pub(crate) fn send_bar(fraction: f32, width: usize, swing: Option<f32>) -> String {
    let fraction = fraction.clamp(0.0, 1.0);
    let mut eighths = (fraction * width as f32 * 8.0).round() as usize;
    if fraction > 0.0 {
        eighths = eighths.max(1);
    }
    let marker = swing.map(|p| ((p.clamp(0.0, 1.0) * width as f32) as usize).min(width.saturating_sub(1)));
    // A whole cell is `▇`, not the full block: sends stand in rows one
    // above the other, and full blocks met the row below and fused the
    // list into one slab. The rest of the bar is a quiet dot a cell, so
    // the bar's length still reads where it is empty.
    (0..width)
        .map(|cell| {
            let n = eighths.saturating_sub(cell * 8).min(8);
            match n {
                _ if Some(cell) == marker => '\u{2592}',
                0 => '\u{00b7}',
                8 => '\u{2587}',
                n => LEFT_EIGHTHS[n],
            }
        })
        .collect()
}

/// A level in dBFS as a place on the meter, 0 at the floor, 1 at 0 dBFS.
#[must_use]
pub(crate) fn db_pos(db: f32) -> f32 {
    if db.is_nan() {
        return 0.0;
    }
    ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
}

/// A linear level in dBFS — below the floor for silence, so a meter reads
/// it as empty and a peak number as `-∞`.
#[must_use]
pub(crate) fn dbfs(linear: f32) -> f32 {
    if linear > 0.0 && linear.is_finite() { 20.0 * linear.log10() } else { FLOOR_DB - 1.0 }
}

/// A held peak in four columns: `-4.1`, ` -12`, `  -∞` for nothing.
#[must_use]
pub(crate) fn peak_words(linear: f32) -> String {
    let db = dbfs(linear);
    if db < FLOOR_DB {
        "  -\u{221E}".to_string()
    } else if db > -10.0 {
        format!("{db:>4.1}")
    } else {
        format!("{db:>4.0}")
    }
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

/// Cell `i` of a horizontal meter `w` cells long: the one layout the
/// buffer meter and the line meter both draw.
fn cell_h(i: u16, w: u16, level: Level, bg: Color) -> (char, Style) {
    let g = theme::glow();
    if level.clipped && i + 1 == w {
        return ('\u{25CF}', Style::default().fg(g.clip).bg(bg).add_modifier(Modifier::BOLD));
    }
    let n = eighths_in(db_pos(level.db) * f32::from(w) * 8.0, i);
    let (ch, fg) = if n > 0 {
        (LEFT_EIGHTHS[n], meter_color((f32::from(i) + 0.5) / f32::from(w)))
    } else if Some(i) == peak_cell(level.peak_db, w) {
        ('\u{2595}', g.peak)
    } else {
        ('\u{00B7}', lighten(bg, 10))
    };
    (ch, Style::default().fg(fg).bg(bg))
}

/// A horizontal meter `w` cells long, left to right. The clip light takes
/// the last cell when it is on.
pub(crate) fn meter_h(buf: &mut Buffer, x: u16, y: u16, w: u16, level: Level, bg: Color) {
    for i in 0..w {
        let (ch, style) = cell_h(i, w, level, bg);
        put(buf, x + i, y, ch, style);
    }
    super::meter_px::meter_h(buf, x, y, w, level, bg);
}

/// An input's level on a line of text: `label`, the meter `width` cells
/// long, its level in dB after it, and `CLIP` in the clip colour while a
/// clip is held. The audio track's panel and the audio setup card draw
/// their inputs with it.
pub(crate) fn input_line(label: &str, linear: f32, width: u16, clipped: bool) -> Line<'static> {
    let db = dbfs(linear);
    let level = Level { db, peak_db: FLOOR_DB - 1.0, clipped };
    let bg = theme::bg_val();
    let mut spans = vec![Span::styled(label.to_string(), theme::dim())];
    spans.extend((0..width).map(|i| {
        let (ch, style) = cell_h(i, width, level, bg);
        Span::styled(ch.to_string(), style)
    }));
    let readout = if db > FLOOR_DB { format!(" {db:>4.0} dB") } else { "   -- dB".to_string() };
    spans.push(Span::styled(readout, theme::dim()));
    if clipped {
        spans.push(Span::styled(" CLIP", Style::default().fg(theme::glow().clip).add_modifier(Modifier::BOLD)));
    }
    Line::from(spans)
}

/// A fader `w` cells long at `v` (0..1): a rail lit in `fg` up to a handle.
pub(crate) fn fader(buf: &mut Buffer, x: u16, y: u16, w: u16, v: f32, fg: Color, bg: Color) {
    rail(buf, x, y, w, v, (fg, lighten(bg, 12)), bg);
}

/// A rail `w` cells long with its handle at `v` (0..1): the rail before
/// the handle in `sides.0`, after it in `sides.1` — a fader lit up to its
/// handle, or a crossfader each of whose ends is its deck's.
pub(crate) fn rail(buf: &mut Buffer, x: u16, y: u16, w: u16, v: f32, sides: (Color, Color), bg: Color) {
    if w == 0 {
        return;
    }
    let at = (v.clamp(0.0, 1.0) * f32::from(w - 1)).round() as u16;
    for i in 0..w {
        let (ch, f) = match i.cmp(&at) {
            std::cmp::Ordering::Less => ('\u{2501}', sides.0),
            std::cmp::Ordering::Equal => ('\u{25CF}', theme::glow().accent),
            std::cmp::Ordering::Greater => ('\u{2500}', sides.1),
        };
        put(buf, x + i, y, ch, Style::default().fg(f).bg(bg));
    }
    super::meter_px::rail(buf, (x, y, w), at, sides);
}

// ── The tall meter and fader: the mixer's ──

/// The lower eighths, for a column that fills from the bottom.
const LOWER_EIGHTHS: [char; 9] = [' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];

/// The ruler a tall fader and its meter share, as a console's scale: where
/// each mark stands from the bottom (0) to the top (1). Not linear — the
/// top half of the height is 0 to −18 dB, where a mix is set, and the last
/// sixth is the fader's makeup above full scale.
const RULER: [(f32, f32); 7] = [(6.0, 1.0), (0.0, 0.86), (-6.0, 0.72), (-12.0, 0.58), (-24.0, 0.38), (-48.0, 0.12), (-60.0, 0.0)];

/// The marks the ruler is labelled at, top to bottom; a short meter keeps
/// only the first of each pair it has no room for.
pub(crate) const RULER_MARKS: [f32; 6] = [6.0, 0.0, -6.0, -12.0, -24.0, -48.0];

/// A level in dB as a place on the shared ruler, 0 at the bottom (−60 and
/// below, and silence) to 1 at +6.
#[must_use]
pub(crate) fn ruler_pos(db: f32) -> f32 {
    if db.is_nan() || db <= RULER[RULER.len() - 1].0 {
        return 0.0;
    }
    if db >= RULER[0].0 {
        return 1.0;
    }
    RULER
        .windows(2)
        .find(|w| db >= w[1].0)
        .map_or(0.0, |w| w[1].1 + (db - w[1].0) / (w[0].0 - w[1].0) * (w[0].1 - w[1].1))
}

/// A place on the shared ruler back as dB: what a meter's cell is
/// coloured by.
#[must_use]
pub(super) fn ruler_db(pos: f32) -> f32 {
    RULER
        .windows(2)
        .find(|w| pos >= w[1].1)
        .map_or(RULER[RULER.len() - 1].0, |w| w[1].0 + (pos - w[1].1) / (w[0].1 - w[1].1) * (w[0].0 - w[1].0))
}

/// The row of a column `h` tall, counted from its top, that place `pos`
/// on the ruler falls in.
#[must_use]
pub(crate) fn ruler_row(pos: f32, h: u16) -> u16 {
    let from_bottom = ((pos.clamp(0.0, 1.0) * f32::from(h)) as u16).min(h.saturating_sub(1));
    h.saturating_sub(1) - from_bottom
}

/// A tall meter's colour at a level, as a mixing desk's: the theme's quiet
/// colour, already bright at the bottom and full by −12 dB, then loud to
/// −3 dB, then hot. Not the short meters' gradient, whose quiet end sinks
/// into the background so a row of them reads as one line: a tall column
/// is looked at, and it has to glow from the first eighth.
#[must_use]
pub(crate) fn tall_color(db: f32) -> Color {
    let g = theme::glow();
    let pct = |f: f32| (f.clamp(0.0, 1.0) * 100.0) as u16;
    if db < -12.0 {
        let lift = (db - FLOOR_DB) / (-12.0 - FLOOR_DB);
        blend(blend(theme::bg_val(), g.meter_lo, 75), g.meter_lo, pct(lift))
    } else if db < -3.0 {
        blend(g.meter_lo, g.meter_mid, pct((db + 12.0) / 9.0))
    } else {
        blend(g.meter_mid, g.meter_hot, pct((db + 3.0) / 3.0))
    }
}

/// A tall meter: a column `w` cells wide and `h` tall with its top left at
/// (x, y), filled from the bottom in eighths on the shared ruler, coloured
/// by [`tall_color`] at each cell's level, the held peak a bright bar over
/// it. The clip light is the caller's (it sits above).
pub(crate) fn meter_v(buf: &mut Buffer, (x, y): (u16, u16), (w, h): (u16, u16), level: Level, bg: Color) {
    if h == 0 || w == 0 {
        return;
    }
    // Below the meters' floor is silence, as on the short meters: nothing
    // lit, rather than a sliver of the ruler's quiet end.
    let fill = if level.db < FLOOR_DB { 0.0 } else { ruler_pos(level.db) * f32::from(h) * 8.0 };
    let peak = (level.peak_db > FLOOR_DB + 1.0).then(|| ruler_row(ruler_pos(level.peak_db), h));
    for row in 0..h {
        let from_bottom = h - 1 - row;
        let n = eighths_in(fill, from_bottom);
        let centre = (f32::from(from_bottom) + 0.5) / f32::from(h);
        let (ch, style) = if n > 0 {
            (LOWER_EIGHTHS[n], Style::default().fg(tall_color(ruler_db(centre))))
        } else if Some(row) == peak {
            // A thin bright bar, the colour of the level it holds: never
            // taken for the fader's solid cap beside it.
            ('\u{2581}', Style::default().fg(lighten(tall_color(level.peak_db), 25)).add_modifier(Modifier::BOLD))
        } else {
            ('\u{2502}', Style::default().fg(lighten(bg, 14)))
        };
        for i in 0..w {
            // An unlit column is one hairline down its middle, not a wall.
            let ch = if n == 0 && Some(row) != peak && w > 1 && i != w / 2 { ' ' } else { ch };
            put(buf, x + i, y + row, ch, style.bg(bg));
        }
    }
    super::meter_px::meter_v(buf, (x, y), (w, h), level, bg);
}

/// A tall fader: a rail `w` cells wide (an odd number reads best) and `h`
/// tall, lit in `fg` below its cap at `pos` on the ruler, faint above it,
/// and the cap a solid knob across the whole width in `cap` — `▐███▌`, the
/// handle a hand reaches for, which no meter's peak bar can be taken for.
/// Answers the row the cap is on, for the caller's notch on the ruler.
pub(crate) fn fader_v(buf: &mut Buffer, (x, y): (u16, u16), (w, h): (u16, u16), pos: f32, (fg, cap): (Color, Color), bg: Color) -> u16 {
    if h == 0 || w == 0 {
        return y;
    }
    let at = ruler_row(pos, h);
    let mid = w / 2;
    for row in 0..h {
        for i in 0..w {
            let (ch, colour) = match row.cmp(&at) {
                std::cmp::Ordering::Equal if w >= 3 && i == 0 => ('\u{2590}', cap),
                std::cmp::Ordering::Equal if w >= 3 && i + 1 == w => ('\u{258C}', cap),
                std::cmp::Ordering::Equal => ('\u{2588}', cap),
                std::cmp::Ordering::Greater if i == mid => ('\u{2503}', fg),
                std::cmp::Ordering::Less if i == mid => ('\u{2502}', lighten(bg, 16)),
                _ => (' ', bg),
            };
            put(buf, x + i, y + row, ch, Style::default().fg(colour).bg(bg));
        }
    }
    super::meter_px::fader_v(buf, (x, y), (w, h), pos, (fg, cap), bg);
    y + at
}

/// The notch on the ruler beside a tall fader's cap, pointing at it: in
/// column `x`, on the cap's row `cap_y` — in a window, where the cap
/// really is — of the fader `h` rows from `y` at `pos`.
pub(crate) fn fader_notch(buf: &mut Buffer, x: u16, cap_y: u16, (y, h): (u16, u16), pos: f32, colour: Color, bg: Color) {
    put(buf, x, cap_y, '\u{25C2}', Style::default().fg(colour).bg(bg));
    super::meter_px::notch(buf, x, (y, h), pos, colour);
}

/// A bar `w` cells long filled to `fill` (0..1) from the left in eighths
/// of a cell, in `fg`: what a deck has left to play.
pub(crate) fn bar_h(buf: &mut Buffer, x: u16, y: u16, w: u16, fill: f32, fg: Color, bg: Color) {
    let eighths = fill.clamp(0.0, 1.0) * f32::from(w) * 8.0;
    for i in 0..w {
        let n = eighths_in(eighths, i);
        let (ch, f) = if n > 0 { (LEFT_EIGHTHS[n], fg) } else { ('\u{00B7}', lighten(bg, 10)) };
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

    /// The peak number is four columns whatever it says, and silence
    /// reads as minus infinity.
    #[test]
    fn the_peak_number_is_four_columns() {
        for level in [0.0, 1e-9, 0.001, 0.1, 0.6, 1.0, 1.4, f32::NAN] {
            assert_eq!(peak_words(level).chars().count(), 4, "{level}");
        }
        assert_eq!(peak_words(0.0), "  -\u{221E}");
        assert_eq!(peak_words(0.5), "-6.0");
    }

    /// An input's line: the label, a meter the width asked for, the level
    /// in dB, and `CLIP` while a clip is held.
    #[test]
    fn an_input_line_says_its_level_and_its_clip() {
        let line = input_line("in 1 ", 0.5, 10, true);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("in 1 "), "{text}");
        assert!(text.contains("-6 dB") && text.ends_with(" CLIP"), "{text}");
        assert_eq!(line.spans.len(), 1 + 10 + 2);
        let quiet: String = input_line("", 0.0, 4, false).spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(quiet.ends_with("-- dB"), "{quiet}");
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
