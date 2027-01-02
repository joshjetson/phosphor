//! The bands: a bar each, low on the left, as the hardware's LED ladders
//! stood — the voice's level in the effect's colour over the carrier's in
//! dim, so a band the carrier leaves empty shows as a bar with nothing
//! behind it. A held voice turns the bars the cool colour; how unvoiced
//! the voice is, the consonants, is the amber bar at the right.
//!
//! ```text
//!                 ▆        ▂                       HELD
//!   ▃  █▅ ▇█ ▆▄ ▂ █▇  ▅ ▃  █▆ ▃▂             █
//!   █▇ ██ ██ ██ █ ██ ▇█ █▄ ██ ██ ▆▅ ▃  ▂     █
//!  100          1k                      8k   s
//! ```
//!
//! One row (a chain tile) is the bars alone. Read from the effect's
//! [`phosphor_core::fx::BandMeter`]; drawn at rest until it has spoken.

use super::*;

use phosphor_core::fx::{BandFlags, BandMeter, BAND_FLOOR_DB};
use phosphor_dsp::fx::vocoder::{bands_of, centres};

use crate::ui::kit::{put_char, put_str};

/// The bars' travel, in decibels of a band's level: the top follows the
/// loudest band, never below `TOP_DB`, so a sung vowel shows its shape —
/// which bands are up and which down — rather than a row of full bars,
/// while a quiet voice stays short.
const TOP_DB: f32 = -6.0;
const SPAN_DB: f32 = 48.0;

/// A cell filled by eighths, from the bottom.
const EIGHTHS: [char; 9] = [' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}', '\u{2587}', '\u{2588}'];

/// How much of a bar's height a level of `db` fills, with `top` at the top.
fn fraction(db: f32, top: f32) -> f32 {
    ((db - top + SPAN_DB) / SPAN_DB).clamp(0.0, 1.0)
}

/// How many eighths of `rows` a level of `db` fills, with `top` at the top.
fn eighths(db: f32, top: f32, rows: u16) -> u16 {
    (fraction(db, top) * f32::from(rows) * 8.0).round() as u16
}

/// The character for row `row` (from the bottom) of a bar `filled` eighths
/// tall.
fn cell(filled: u16, row: u16) -> char {
    EIGHTHS[usize::from(filled.saturating_sub(row * 8).min(8))]
}

/// The band column `x` of a bank `width` cells wide shows, or `None` for
/// the cell of space left between bands when each has three or more.
fn band_at(x: u16, width: u16, bands: usize) -> Option<usize> {
    let (x, width) = (usize::from(x), usize::from(width));
    let band = x * bands / width;
    let per = width / bands.max(1);
    (per < 3 || (x + 1) * bands / width == band).then_some(band)
}

/// What the face says in place of bars when the vocoder has nothing to
/// shape: no voice, or on the mic's own track no carrier.
fn missing(slot: &FxInstance, meter: Option<&BandMeter>) -> Option<&'static str> {
    use phosphor_dsp::fx::vocoder::{carrier_of, role_of, Carrier, Role};
    let params = &slot.params;
    let needs_key = role_of(params) == Role::Key || carrier_of(params) == Carrier::Track;
    let heard = slot.key.source.is_some() && meter.is_none_or(|m| m.flags().engaged);
    if !needs_key || heard {
        return None;
    }
    Some(if role_of(params) == Role::Key { "no voice \u{00b7} enter on voice picks one" } else { "no carrier \u{00b7} enter on source picks one" })
}

/// The bands, at any size: a chain tile's one row or a panel's many.
pub(in crate::ui::fx) fn picture(buf: &mut Buffer, area: Rect, slot: &FxInstance, ink: Color) {
    if area.width < 6 || area.height == 0 {
        return;
    }
    // Bypassed, the effect stops publishing: its bars rest rather than
    // freeze where they were.
    let meter = slot.bands.as_deref().filter(|_| slot.is_active());
    let bands = meter.map(BandMeter::bands).filter(|&b| b > 0).unwrap_or_else(|| bands_of(&slot.params));
    let flags = meter.map(BandMeter::flags).unwrap_or_default();
    let labels = area.height >= 3;
    let rows = if labels { area.height - 1 } else { area.height };
    // The consonants' bar takes the last column, a space before it, where
    // there is room for both beside a column a band.
    let unvoiced = area.width as usize >= bands + 4;
    let width = if unvoiced { area.width - 2 } else { area.width };
    let level_style = Style::default().fg(if flags.holding { theme::glow().left_hand } else { ink });
    let read = |band: usize| meter.map_or((BAND_FLOOR_DB, BAND_FLOOR_DB), |m| m.band(band));
    let top = (0..bands).map(|b| read(b).0.max(read(b).1)).fold(TOP_DB, f32::max);

    for x in 0..width {
        let Some(band) = band_at(x, width, bands) else { continue };
        let (level, carrier) = read(band);
        let (lit, behind) = (eighths(level, top, rows), eighths(carrier, top, rows));
        // A band at rest is a dot on the floor, so the bank reads as bands
        // before anything sounds.
        let first = usize::from(x) == 0 || (usize::from(x) - 1) * bands / usize::from(width) != band;
        for row in 0..rows {
            let y = area.y + rows - 1 - row;
            let (ch, style) = match (cell(lit, row), cell(behind, row)) {
                (' ', ' ') if row == 0 && first => ('\u{00b7}', theme::dim()),
                (' ', ' ') => continue,
                (' ', back) => (back, theme::quiet()),
                (front, _) => (front, level_style),
            };
            put_char(buf, area.x + x, y, ch, style);
        }
    }
    if unvoiced {
        let x = area.right() - 1;
        let filled = (meter.map_or(0.0, BandMeter::unvoiced).clamp(0.0, 1.0) * f32::from(rows) * 8.0).round() as u16;
        for row in 0..rows {
            let ch = cell(filled, row);
            if ch != ' ' {
                put_char(buf, x, area.y + rows - 1 - row, ch, theme::amber_bright());
            }
        }
    }
    let bank = Bank { area: Rect { height: rows, ..area }, width, bands, top, consonants: unvoiced };
    let level_ink = level_style.fg.unwrap_or(ink);
    crate::pixels::add(buf, bank.area, crate::pixels::Takes::Ink, |pen| smooth(pen, &bank, &read, level_ink, meter.map_or(0.0, BandMeter::unvoiced)));
    if labels {
        label_row(buf,Rect { y: area.bottom() - 1, height: 1, width, ..area }, slot, bands);
        if unvoiced {
            put_char(buf, area.right() - 1, area.bottom() - 1, 's', theme::dim());
        }
    }
    if rows >= 2 {
        status(buf, Rect { height: 1, ..area }, meter, flags);
    }
    if let Some(words) = missing(slot, meter).filter(|_| rows >= 2) {
        let w = words.chars().count() as u16;
        if w <= area.width {
            put_str(buf, area.x + (area.width - w) / 2, area.y + rows / 2, words, theme::muted());
        }
    }
}

/// Where the bars were drawn: their rows, the columns the bands share, how
/// many bands, the level at the top, and whether the consonants' bar has
/// the last column.
struct Bank {
    area: Rect,
    width: u16,
    bands: usize,
    top: f32,
    consonants: bool,
}

/// The bars in full resolution, for a window: each band a slim rounded bar
/// over the columns its cells took, the carrier's level a faint bar behind
/// the voice's lit one, a band at rest a dot on the floor, and the
/// consonants the amber bar at the right — every height from the same
/// reading and scale as the eighth blocks, only not rounded to an eighth.
fn smooth(pen: &mut crate::pixels::Pen, bank: &Bank, read: &dyn Fn(usize) -> (f32, f32), ink: Color, unvoiced: f32) {
    use crate::pixels::{Ink, Shape};
    let (x0, floor, tall) = (f32::from(bank.area.x), f32::from(bank.area.bottom()), f32::from(bank.area.height));
    let bar = |from: f32, to: f32, height: f32| [from, floor - height * tall, to, floor];
    let behind = theme::quiet().fg.unwrap_or(ink);
    let mut x = 0;
    while x < bank.width {
        let Some(band) = band_at(x, bank.width, bank.bands) else {
            x += 1;
            continue;
        };
        // The band's run of columns.
        let start = x;
        while x < bank.width && band_at(x, bank.width, bank.bands) == Some(band) {
            x += 1;
        }
        // Slim, in the middle of the band's columns, as an LED ladder
        // stands in its slot; the carrier's a little wider behind it.
        let middle = x0 + (f32::from(start) + f32::from(x)) / 2.0;
        let half = (f32::from(x - start) * 0.22).clamp(0.2, 0.6);
        let (from, to) = (middle - half, middle + half);
        let (level, carrier) = read(band);
        let (lit, back) = (fraction(level, bank.top), fraction(carrier, bank.top));
        // At rest where the cells are: under an eighth of a row.
        let rows = bank.area.height;
        if eighths(level, bank.top, rows) == 0 && eighths(carrier, bank.top, rows) == 0 {
            pen.shape(Shape::Dot { x: (from + to) / 2.0, y: floor - 0.2, size: 2.5, ink: Ink::solid(theme::dim_val()) });
            continue;
        }
        if back > 0.0 {
            pen.shape(Shape::Box { at: bar(from - 0.15, to + 0.15, back), inset: 0.0, round: 2.0, hollow: 0.0, ink: Ink::faded(behind, 70) });
        }
        if lit > 0.0 {
            let at = bar(from, to, lit);
            pen.shape(Shape::Glow { at, soft: 4.0, ink: Ink::faded(ink, 45) });
            pen.shape(Shape::Shade { at, round: 2.0, top: Ink::solid(theme::lighten(ink, 20)), bottom: Ink::solid(ink) });
        }
    }
    let height = unvoiced.clamp(0.0, 1.0);
    if bank.consonants && height > 0.0 {
        let x = x0 + f32::from(bank.area.width) - 1.0;
        let amber = theme::amber_bright_val();
        pen.shape(Shape::Shade { at: bar(x + 0.2, x + 0.8, height), round: 2.0, top: Ink::solid(amber), bottom: Ink::faded(amber, 160) });
    }
}

/// The frequencies under the bars: the lowest band, the one nearest a
/// kilohertz, the highest — and a formant shift, where one is set.
fn label_row(buf: &mut Buffer, area: Rect, slot: &FxInstance, bands: usize) {
    use phosphor_dsp::fx::vocoder::{PARAM_FORMANT, PARAM_HIGH_HZ, PARAM_LOW_HZ};
    let p = |i: usize| f64::from(slot.params.get(i).copied().unwrap_or(0.0));
    let hz = centres(bands, p(PARAM_LOW_HZ), p(PARAM_HIGH_HZ));
    let middle = (0..bands).min_by(|&a, &b| (hz[a].ln() - 1000f64.ln()).abs().total_cmp(&(hz[b].ln() - 1000f64.ln()).abs()));
    let column = |band: usize| area.x + (band * usize::from(area.width) / bands.max(1)) as u16;
    let mut end = area.x;
    for band in [Some(0), middle, Some(bands.saturating_sub(1))].into_iter().flatten() {
        let text = hz_label(hz[band] as f32);
        let x = column(band).max(end).min(area.right().saturating_sub(text.len() as u16));
        if x < end || x + text.len() as u16 > area.right() {
            continue;
        }
        end = put_str(buf, x, area.y, &text, theme::dim()) + 1;
    }
    let formant = p(PARAM_FORMANT);
    if formant != 0.0 {
        let words = format!("formant {formant:+.0} st");
        let x = area.right().saturating_sub(words.len() as u16 + 6);
        if x > end + 1 {
            put_str(buf, x, area.y, &words, theme::muted());
        }
    }
}

/// The top row's right end: a hold, and the note the robot is singing.
fn status(buf: &mut Buffer, area: Rect, meter: Option<&BandMeter>, flags: BandFlags) {
    let mut words = Vec::new();
    if let Some(hz) = meter.and_then(BandMeter::pitch) {
        let note = (69.0 + 12.0 * (f64::from(hz) / 440.0).log2()).round().clamp(0.0, 127.0) as u8;
        words.push((format!("sings {}", phosphor_midi::note::note_name(note)), theme::muted()));
    }
    if flags.holding {
        let held = if flags.held_nothing { "HELD \u{00b7} nothing yet" } else { "HELD" };
        words.push((held.to_string(), Style::default().fg(theme::glow().left_hand).add_modifier(Modifier::BOLD)));
    }
    let mut x = area.right();
    for (text, style) in words.into_iter().rev() {
        let w = text.chars().count() as u16 + 1;
        if x < area.x + w {
            break;
        }
        x -= w;
        put_str(buf, x, area.y, &text, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar fills from the bottom by eighths, nothing below the floor and
    /// all of it at the top.
    #[test]
    fn a_bar_fills_by_eighths() {
        assert_eq!(eighths(TOP_DB - SPAN_DB - 10.0, TOP_DB, 4), 0);
        assert_eq!(eighths(TOP_DB, TOP_DB, 4), 32);
        assert_eq!(eighths(TOP_DB - SPAN_DB / 2.0, TOP_DB, 4), 16);
        assert_eq!(cell(12, 0), '\u{2588}');
        assert_eq!(cell(12, 1), '\u{2584}');
        assert_eq!(cell(12, 2), ' ');
    }
}
