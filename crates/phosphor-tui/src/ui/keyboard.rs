//! The keyboard: one drawn keyboard, three rooms.
//!
//! The practice room paints fingering on it, the sampler paints its pads
//! and the chordulator paints the chord the hands are holding, so the
//! geometry lives here once — which keys are black, where a black key sits
//! over the white ones beside it, how many whites fit in a width, and which
//! column a given key lands in. What a key *means* stays with the caller: it
//! answers with a colour and, if it wants one, a glyph for the key's face,
//! and names what a click on the key is (see [`Shape::register`]). Nothing
//! about practice targets, pads or chords reaches this module.
//!
//! A keyboard comes in a [`Shape`]: the sampler's band, five rows of keys
//! two cells wide, and the grand keyboard the chordulator and the practice
//! room draw, four cells a key with a hairline between whites and each C
//! named on its key.

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::hit::{HitMap, Target};
use crate::theme;

/// The margin to the left of a keyboard, in cells. Matched on the right so
/// a keyboard that fills its space still has air at both ends.
pub(super) const MARGIN: usize = 2;

/// How many rows the sampler's band occupies.
pub(super) const ROWS: usize = Shape::BAND.rows;

/// The proportions of a drawn keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shape {
    /// How wide a white key is drawn, in cells.
    pub key_w: usize,
    /// How many rows the keys take.
    pub rows: usize,
    /// How far down the black keys reach.
    pub black_rows: usize,
    /// Where a black key starts, in cells from the left edge of the white
    /// key below it, and how wide it is. Past the white key's right edge it
    /// carries on over the next one, as a real black key straddles two.
    pub black_at: usize,
    pub black_w: usize,
    /// Whether a white key's last cell is the hairline that parts it from
    /// the next — a keyboard of wide keys with no gap reads as one slab.
    pub gap: bool,
    /// Whether every C is named on its key, so the octaves can be counted.
    pub names: bool,
    /// Whether a white key at rest is drawn in [`theme::key_ivory`] rather than the
    /// band's dark rest — a keyboard big enough to be looked at, not only
    /// read.
    pub ivory: bool,
}

impl Shape {
    /// The sampler's band: five rows, because that is the fewest that reads
    /// as a keyboard — the upper three carry the black keys over the white
    /// ones' shoulders — and white keys two cells wide, the narrowest a key
    /// can be and still carry a character with air beside it.
    pub const BAND: Shape = Shape { key_w: 2, rows: 5, black_rows: 3, black_at: 1, black_w: 1, gap: false, names: false, ivory: false };

    /// The band's proportions at another height, for a pane too short for
    /// five rows. The black keys keep three fifths of the height.
    pub const fn band(rows: usize) -> Shape {
        Shape { rows, black_rows: black_rows_of(rows), ..Self::BAND }
    }

    /// The grand keyboard, `rows` tall: keys four cells wide with a black
    /// key three cells wide centred on the line between two whites.
    pub const fn grand(rows: usize) -> Shape {
        Shape { key_w: 4, rows, black_rows: black_rows_of(rows), black_at: 2, black_w: 3, gap: true, names: true, ivory: true }
    }

    /// How many white keys a keyboard of `width` cells can show.
    pub fn whites_fitting(self, width: usize) -> usize {
        width.saturating_sub(MARGIN * 2) / self.key_w
    }

    /// How wide a keyboard of `whites` white keys is, margins included.
    pub fn width_of(self, whites: usize) -> usize {
        whites * self.key_w + MARGIN * 2
    }

    /// The cell a white key's glyph sits in, from its left edge: the middle
    /// of the key's face, gap aside.
    fn white_glyph_at(self) -> usize {
        (self.key_w - 1 - usize::from(self.gap)) / 2
    }

    /// The cell a black key's glyph sits in, from the white key below it.
    fn black_glyph_at(self) -> usize {
        self.black_at + (self.black_w - 1) / 2
    }

    /// The row a black key's glyph is written on: the middle of its height.
    fn black_glyph_row(self) -> usize {
        self.black_rows / 2
    }

    /// The column a key's glyph — or a marker over or under the key — sits
    /// in, counted from the left edge of the keyboard.
    pub fn column_of(self, lo: u8, note: u8) -> usize {
        if is_black(note) {
            MARGIN + white_index(lo, note.saturating_sub(1)) * self.key_w + self.black_glyph_at()
        } else {
            MARGIN + white_index(lo, note) * self.key_w + self.white_glyph_at()
        }
    }

    /// The lowest key of a window `width` cells wide over `lo..=hi` that
    /// keeps `from..=to` in sight, centred on it.
    ///
    /// Stepping is in whole white keys, so a keyboard that scrolls never
    /// shifts by half a key — a keyboard whose C moves by one cell stops
    /// reading as a keyboard. The action is centred rather than nudged to
    /// the edge, so the keys either side of it are visible for the same
    /// reason a piano roll scrolls before the cursor reaches the frame. A
    /// span wider than the window keeps its middle.
    pub fn window_lo(self, lo: u8, hi: u8, width: usize, from: u8, to: u8) -> u8 {
        let total = white_index(lo, hi) + 1;
        let shown = self.whites_fitting(width).min(total);
        if shown == 0 || shown >= total {
            return lo;
        }
        let anchor = |n: u8| white_index(lo, if is_black(n) { n.saturating_sub(1) } else { n });
        let middle = (anchor(from.max(lo)) + anchor(to.clamp(lo, hi))) / 2;
        white_at(lo, middle.saturating_sub(shown / 2).min(total - shown))
    }

    /// Draw the keys from `lo` to `hi` into [`Shape::rows`] lines, asking
    /// `paint` what each one looks like.
    pub fn draw(self, lo: u8, hi: u8, width: usize, paint: impl Fn(u8) -> KeyPaint) -> Vec<Line<'static>> {
        let shown = self.whites_fitting(width).min(white_index(lo, hi) + 1);
        let whites: Vec<u8> = (lo..=hi).filter(|n| !is_black(*n)).take(shown).collect();
        // Each key asked once, not once per cell: the cells below look the
        // answer up by note.
        let mut faces = [None; 128];
        let top = whites.last().map_or(lo, |w| w.saturating_add(1).min(hi));
        for note in lo..=top.min(127) {
            faces[usize::from(note)] = Some(paint(note));
        }
        let face = |note: u8| faces[usize::from(note & 0x7F)].unwrap_or_else(|| KeyPaint::plain(note));

        (0..self.rows)
            .map(|row| {
                let mut row_spans = Runs::default();
                // The margin gives way before the keys do: a keyboard drawn
                // in fewer cells than its own margin must still not run off
                // the end.
                for _ in 0..MARGIN.min(width) {
                    row_spans.push(' ', theme::bg());
                }
                for (i, &white) in whites.iter().enumerate() {
                    for off in 0..self.key_w {
                        let (ch, style) = self.cell(row, off, white, whites.get(i.wrapping_sub(1)).copied(), hi, &face);
                        row_spans.push(ch, style);
                    }
                }
                row_spans.finish()
            })
            .collect()
    }

    /// Say where each key [`Shape::draw`] drew into `area` lies, as the
    /// target `of` its note: the white keys, and the black ones over their
    /// shoulders on top of them — the same arithmetic as the cells.
    pub fn register(self, lo: u8, hi: u8, area: Rect, hits: &mut HitMap, of: impl Fn(u8) -> Target) {
        let width = usize::from(area.width);
        let shown = self.whites_fitting(width).min(white_index(lo, hi) + 1);
        let whites = || (lo..=hi).filter(|n| !is_black(*n)).take(shown).enumerate();
        let fit = |x: usize, w: usize, rows: usize| {
            let x = area.x + x as u16;
            let w = (w as u16).min(area.right().saturating_sub(x));
            Rect::new(x, area.y, w, (rows as u16).min(area.height))
        };
        for (i, white) in whites() {
            hits.add(fit(MARGIN + i * self.key_w, self.key_w - usize::from(self.gap), self.rows), of(white));
        }
        for (i, white) in whites().filter(|&(_, w)| has_black_after(w, hi)) {
            hits.add(fit(MARGIN + i * self.key_w + self.black_at, self.black_w, self.black_rows), of(white + 1));
        }
    }

    /// One cell of the keyboard: `off` cells into white key `white`, on
    /// `row`, with `prev` the white key to its left.
    fn cell(self, row: usize, off: usize, white: u8, prev: Option<u8>, hi: u8, face: &impl Fn(u8) -> KeyPaint) -> (char, Style) {
        if row < self.black_rows {
            // The black key above this white's right shoulder, or the end
            // of the one coming over from the left.
            let own = has_black_after(white, hi) && (self.black_at..self.black_at + self.black_w).contains(&off);
            let spill = (self.black_at + self.black_w).saturating_sub(self.key_w);
            let from_left = prev.filter(|&p| has_black_after(p, hi) && off < spill);
            let black = if own { Some(white + 1) } else { from_left.map(|p| p + 1) };
            if let Some(black) = black {
                let k = face(black);
                let glyph = (own && row == self.black_glyph_row() && off == self.black_glyph_at()).then_some(k.glyph).flatten();
                return (glyph.unwrap_or(' '), Style::default().bg(k.bg).fg(k.glyph_fg).add_modifier(Modifier::BOLD));
            }
        }
        let mut k = face(white);
        if k.rest && self.ivory {
            k.bg = theme::key_ivory();
        }
        let style = Style::default().bg(k.bg);
        if self.gap && off == self.key_w - 1 {
            return ('\u{2595}', style.fg(theme::bg_val()));
        }
        if row + 1 == self.rows {
            if let Some(glyph) = k.glyph.filter(|_| off == self.white_glyph_at()) {
                return (glyph, style.fg(k.glyph_fg).add_modifier(Modifier::BOLD));
            }
            // Each C named on its key, the glyph's place taken only by a
            // glyph — the finger that belongs there says more than the name.
            if self.names && white.is_multiple_of(12) && k.glyph.is_none() {
                let name = phosphor_midi::note::note_name(white);
                if let Some(ch) = name.chars().nth(off) {
                    return (ch, style.fg(theme::blend(k.bg, theme::bg_val(), 55)));
                }
            }
        }
        (' ', style)
    }
}

const fn black_rows_of(rows: usize) -> usize {
    (rows * 3 + 2) / 5
}

/// A row's cells gathered into runs of one style, so a row is a handful of
/// spans rather than one a cell.
#[derive(Default)]
struct Runs {
    spans: Vec<Span<'static>>,
    text: String,
    style: Style,
}

impl Runs {
    fn push(&mut self, ch: char, style: Style) {
        if style != self.style && !self.text.is_empty() {
            self.spans.push(Span::styled(std::mem::take(&mut self.text), self.style));
        }
        self.style = style;
        self.text.push(ch);
    }

    fn finish(mut self) -> Line<'static> {
        if !self.text.is_empty() {
            self.spans.push(Span::styled(self.text, self.style));
        }
        Line::from(self.spans)
    }
}

/// A row over or under the keys — a caret, the split, a dot under each key
/// down — with characters placed by column, the columns
/// [`Shape::column_of`] names.
pub(super) struct Marks {
    cells: Vec<(char, Style)>,
}

impl Marks {
    pub fn new(width: usize) -> Self {
        Self { cells: vec![(' ', theme::bg()); width] }
    }

    /// One character at `at`; past the right edge it is dropped.
    pub fn put(&mut self, at: usize, ch: char, style: Style) {
        if let Some(cell) = self.cells.get_mut(at) {
            *cell = (ch, style);
        }
    }

    pub fn text(&mut self, at: usize, text: &str, style: Style) {
        for (i, ch) in text.chars().enumerate() {
            self.put(at + i, ch, style);
        }
    }

    pub fn line(self) -> Line<'static> {
        let mut runs = Runs::default();
        for (ch, style) in self.cells {
            runs.push(ch, style);
        }
        runs.finish()
    }
}

pub(super) fn is_black(note: u8) -> bool {
    matches!(note % 12, 1 | 3 | 6 | 8 | 10)
}

/// White-key index of a note counted from `lo`, white keys only.
pub(super) fn white_index(lo: u8, note: u8) -> usize {
    (lo..note).filter(|n| !is_black(*n)).count()
}

/// The white key `index` places above `lo`, clamped to the top of the MIDI
/// range so a runaway count cannot spin.
fn white_at(lo: u8, index: usize) -> u8 {
    let mut note = lo;
    let mut seen = 0;
    while note < 127 {
        if !is_black(note) {
            if seen == index {
                return note;
            }
            seen += 1;
        }
        note += 1;
    }
    note
}

/// Whether a black key is drawn on `white`'s right shoulder.
fn has_black_after(white: u8, hi: u8) -> bool {
    let black = white.saturating_add(1);
    black <= hi && is_black(black)
}

/// Where a key's cell starts on the sampler's band — see
/// [`Shape::column_of`].
pub(super) fn column_of(lo: u8, note: u8) -> usize {
    Shape::BAND.column_of(lo, note)
}

/// The lowest key of a band `width` cells wide that keeps `cursor` in
/// sight — see [`Shape::window_lo`].
pub(super) fn window_lo(lo: u8, hi: u8, width: usize, cursor: u8) -> u8 {
    Shape::BAND.window_lo(lo, hi, width, cursor, cursor)
}

/// The sampler's band — see [`Shape::draw`].
pub(super) fn band(lo: u8, hi: u8, width: usize, paint: impl Fn(u8) -> KeyPaint) -> Vec<Line<'static>> {
    Shape::BAND.draw(lo, hi, width, paint)
}

/// How a key is painted this frame.
#[derive(Clone, Copy)]
pub(super) struct KeyPaint {
    pub bg: Color,
    /// A character for the key's face — a finger number, a layer count.
    pub glyph: Option<char>,
    pub glyph_fg: Color,
    /// Whether the key is at rest — nothing on it — so the shape may draw
    /// it in its own resting colour (the grand keyboard's ivory).
    rest: bool,
}

impl KeyPaint {
    /// A key with nothing on it, in whichever of the two resting colours
    /// its kind takes.
    pub fn plain(note: u8) -> Self {
        Self {
            bg: if is_black(note) { black_rest() } else { theme::piano_white_bg() },
            glyph: None,
            glyph_fg: theme::normal_val(),
            rest: true,
        }
    }

    pub fn lit(bg: Color) -> Self {
        Self { bg, glyph: None, glyph_fg: theme::bg_val(), rest: false }
    }

    pub fn with_glyph(mut self, glyph: char, fg: Color) -> Self {
        self.glyph = Some(glyph);
        self.glyph_fg = fg;
        self
    }
}


/// The colour an untouched black key rests at: dark enough to read as the
/// gap between two white keys in every palette. Black, and not faded into
/// the ground: on a light theme the ground is white, and a black key is
/// still black.
pub(super) fn black_rest() -> Color {
    theme::blend(Color::Rgb(0, 0, 0), theme::bg_val(), 40)
}

/// What a glyph is written in on a lit key.
///
/// One of two flat colours, and they earn it: a lit key is a bright colour
/// in every dark palette — amber, green, red, a track colour — and a light
/// character on any of them washes out, so near-black reads on all of them.
/// A light palette lights its keys in deep colours, and there it is white.
pub(super) fn ink() -> Color {
    if theme::light_ground() { Color::Rgb(255, 255, 255) } else { Color::Rgb(12, 12, 12) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(line: &Line) -> usize {
        line.spans.iter().map(|s| s.content.chars().count()).sum()
    }

    /// The band is exactly as wide as it says it is, and never wider than
    /// the space it was given — a row one cell too long is cut in half by
    /// the right edge of the pane it is drawn in.
    #[test]
    fn a_band_fits_the_width_it_was_given() {
        for width in [0, 1, 4, 5, 20, 41, 108, 200] {
            let rows = band(21, 108, width, KeyPaint::plain);
            assert_eq!(rows.len(), ROWS);
            for row in &rows {
                assert!(cells(row) <= width, "{} cells in {width} columns", cells(row));
                assert_eq!(
                    cells(row),
                    MARGIN.min(width) + Shape::BAND.whites_fitting(width).min(52) * Shape::BAND.key_w,
                    "the band drew a different number of keys than it counted",
                );
            }
        }
    }

    /// The grand keyboard keeps to its width too, at every height down to a
    /// single row, and the last black key's far half is cut at the edge
    /// rather than spilling past it.
    #[test]
    fn a_grand_keyboard_fits_the_width_it_was_given() {
        for rows in 1..=9 {
            let shape = Shape::grand(rows);
            for width in [0, 3, 6, 33, 60, 135, 200] {
                let lines = shape.draw(36, 96, width, KeyPaint::plain);
                assert_eq!(lines.len(), rows);
                for line in &lines {
                    assert_eq!(cells(line), MARGIN.min(width) + shape.whites_fitting(width).min(36) * 4);
                }
            }
        }
    }

    /// The caret over a key lands on the key: the column a note is drawn in
    /// is the column [`column_of`] names, black keys included.
    #[test]
    fn a_key_is_where_the_column_says_it_is() {
        // C4 is the 24th white key up from A0; C#4 shares its cell.
        assert_eq!(column_of(21, 60), MARGIN + 23 * 2);
        assert_eq!(column_of(21, 61), MARGIN + 23 * 2 + 1);
        // E and B have no black key above them, so the next white starts
        // one cell along as usual.
        assert_eq!(column_of(21, 65) - column_of(21, 64), 2);
    }

    /// On the grand keyboard a black key's glyph sits on the line between
    /// the two whites it straddles, and the cell there is the black key's
    /// colour, not the white's.
    #[test]
    fn a_grand_black_key_straddles_its_whites() {
        let shape = Shape::grand(6);
        let red = Color::Rgb(200, 0, 0);
        let lines = shape.draw(48, 72, 200, |n| if n == 49 { KeyPaint::lit(red) } else { KeyPaint::plain(n) });
        let col = shape.column_of(48, 49);
        assert_eq!(col, MARGIN + 3, "C# sits over the line between C and D");
        let mut seen = 0;
        for span in &lines[0].spans {
            let n = span.content.chars().count();
            if (seen..seen + n).contains(&col) {
                assert_eq!(span.style.bg, Some(red));
                return;
            }
            seen += n;
        }
        panic!("C# is not on the keyboard");
    }

    /// A window too narrow for the bed scrolls in whole keys and keeps the
    /// cursor on the screen, at either end of the keyboard.
    #[test]
    fn the_window_keeps_the_cursor_in_sight() {
        let (lo, hi) = (21u8, 108u8);
        for width in [20usize, 40, 60, 90] {
            for cursor in [21u8, 22, 40, 60, 61, 100, 108] {
                let start = window_lo(lo, hi, width, cursor);
                assert!(!is_black(start), "the band starts on a black key");
                let shown = Shape::BAND.whites_fitting(width).min(white_index(lo, hi) + 1);
                let anchor = if is_black(cursor) { cursor - 1 } else { cursor };
                assert!(anchor >= start, "cursor {cursor} is left of the window");
                assert!(
                    white_index(start, anchor) < shown,
                    "cursor {cursor} is right of a {width}-wide window",
                );
            }
        }
        // A window with room for the whole bed does not scroll at all.
        assert_eq!(window_lo(lo, hi, 200, 108), lo);
    }

    /// A span that fits keeps both its ends in the window, at any width
    /// that has room for it.
    #[test]
    fn the_window_keeps_a_span_in_sight() {
        let shape = Shape::grand(5);
        let (from, to) = (41u8, 75u8); // F2 to D#5
        for width in [100usize, 140, 200] {
            let start = shape.window_lo(24, 108, width, from, to);
            let shown = shape.whites_fitting(width);
            assert!(start <= from, "the span's bottom is off the left at {width}");
            assert!(white_index(start, to - 1) < shown, "the span's top is off the right at {width}");
        }
    }
}
