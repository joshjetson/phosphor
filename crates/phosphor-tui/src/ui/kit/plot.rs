//! The braille plot: a canvas of dots, two across and four down to a cell,
//! that every curve on the screen is drawn on — the EQ's response, the
//! envelope, the filter, the compressor's transfer, the LFO, the digits of
//! the big position display and the rings of the knobs.
//!
//! A cell takes the ink of the strongest dot in it, so a highlighted trace
//! drawn over a plain one wins the cells it passes through and leaves the
//! rest alone. Drawing writes ink only: the background under a curve is the
//! caller's, so a tinted area under it shows through.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

/// The bit for one dot of a braille cell: `row` 0-3 from the top, left or
/// right column. Unicode numbers the first three rows down each column and
/// gives the fourth row the two high bits.
#[must_use]
pub(crate) fn braille_bit(row: usize, right: bool) -> u8 {
    match (row, right) {
        (0, false) => 0x01,
        (1, false) => 0x02,
        (2, false) => 0x04,
        (3, false) => 0x40,
        (0, true) => 0x08,
        (1, true) => 0x10,
        (2, true) => 0x20,
        _ => 0x80,
    }
}

/// Whether `c` is a braille cell with any dot set: what a plot drew, as
/// told apart from text and from a blank.
#[must_use]
pub(crate) fn is_braille(c: char) -> bool {
    ('\u{2801}'..='\u{28FF}').contains(&c)
}

/// The braille character for a cell's eight dots.
#[must_use]
pub(crate) fn braille_char(bits: u8) -> char {
    char::from_u32(0x2800 + u32::from(bits)).unwrap_or(' ')
}

/// A braille canvas `w` cells by `h` rows; dots are addressed from the top
/// left, `2w` across and `4h` down.
pub(crate) struct Dots {
    w: usize,
    h: usize,
    bits: Vec<u8>,
    /// Each cell's ink and the strength of the dot that set it.
    ink: Vec<(u8, Style)>,
}

impl Dots {
    #[must_use]
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, bits: vec![0; w * h], ink: vec![(0, Style::default()); w * h] }
    }

    /// Dots across.
    #[must_use]
    pub fn dw(&self) -> usize {
        self.w * 2
    }

    /// Dots down.
    #[must_use]
    pub fn dh(&self) -> usize {
        self.h * 4
    }

    /// Set one dot. Off the canvas is nothing: a curve that leaves the
    /// window is clipped, not wrapped. The cell's ink is the strongest
    /// dot's; a tie goes to the later one.
    pub fn set(&mut self, x: i32, y: i32, ink: Style, strength: u8) {
        if x < 0 || y < 0 || x as usize >= self.dw() || y as usize >= self.dh() {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let i = (y / 4) * self.w + x / 2;
        self.bits[i] |= braille_bit(y % 4, x % 2 == 1);
        if strength >= self.ink[i].0 {
            self.ink[i] = (strength, ink);
        }
    }

    /// A straight run of dots between two points, both ends included.
    pub fn line(&mut self, from: (i32, i32), to: (i32, i32), ink: Style, strength: u8) {
        let (x1, y1) = to;
        let (mut x, mut y) = from;
        let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
        let (sx, sy) = (if x < x1 { 1 } else { -1 }, if y < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.set(x, y, ink, strength);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// A curve through one height per dot column, in dots from the top,
    /// each joined to the last so a steep stretch stays one unbroken line.
    /// `None` is a gap: the line lifts there and starts again after it.
    pub fn curve(&mut self, ys: &[Option<f32>], ink: Style, strength: u8) {
        let mut last: Option<(i32, i32)> = None;
        for (x, y) in ys.iter().enumerate() {
            match y.filter(|y| y.is_finite()) {
                Some(y) => {
                    let here = (x as i32, y.round() as i32);
                    match last {
                        Some(prev) => self.line(prev, here, ink, strength),
                        None => self.set(here.0, here.1, ink, strength),
                    }
                    last = Some(here);
                }
                None => last = None,
            }
        }
    }

    /// One cell: its braille character and ink, or `None` when no dot in
    /// it is set — for a caller assembling a grid of its own.
    #[must_use]
    pub fn cell(&self, cx: usize, cy: usize) -> Option<(char, Style)> {
        let i = cy * self.w + cx;
        let bits = *self.bits.get(i)?;
        (bits != 0).then(|| (braille_char(bits), self.ink[i].1))
    }

    /// Write the dots into the buffer with the top left at `(x, y)`, ink
    /// only: each cell keeps the background it had.
    pub fn blit(&self, buf: &mut Buffer, x: u16, y: u16) {
        for cy in 0..self.h {
            for cx in 0..self.w {
                let Some((ch, ink)) = self.cell(cx, cy) else { continue };
                let at = (x + cx as u16, y + cy as u16);
                if !buf.area.contains(at.into()) {
                    continue;
                }
                let c = &mut buf[at];
                c.set_char(ch);
                if let Some(fg) = ink.fg {
                    c.set_fg(fg);
                }
                c.modifier.insert(ink.add_modifier);
            }
        }
    }
}

/// The frequency axis every response is drawn on: 20 Hz to 20 kHz, log.
const HZ_LOW: f64 = 20.0;
const HZ_HIGH: f64 = 20_000.0;

/// The frequency at `t` (0..1) across a frequency axis.
#[must_use]
pub(crate) fn hz_at(t: f64) -> f64 {
    HZ_LOW * (HZ_HIGH / HZ_LOW).powf(t)
}

/// Where a frequency falls across the axis, 0..1, or `None` when it is off
/// either end.
#[must_use]
pub(crate) fn hz_frac(hz: f64) -> Option<f64> {
    (HZ_LOW..=HZ_HIGH).contains(&hz).then(|| (hz / HZ_LOW).ln() / (HZ_HIGH / HZ_LOW).ln())
}

/// The heights, in dots from the top, of `f` sampled once per dot column
/// across a canvas `dw` dots wide and `dh` high. `f` takes x in 0..1 and
/// answers y in 0..1 upward, or `None` for a gap; y is clamped, so a curve
/// pushed past the window flattens on its edge instead of leaving it.
#[must_use]
pub(crate) fn sample(dw: usize, dh: usize, f: &dyn Fn(f64) -> Option<f64>) -> Vec<Option<f32>> {
    let span = (dw.max(2) - 1) as f64;
    let top = (dh.max(1) - 1) as f64;
    (0..dw)
        .map(|x| f(x as f64 / span).filter(|y| y.is_finite()).map(|y| ((1.0 - y.clamp(0.0, 1.0)) * top) as f32))
        .collect()
}

/// Plot `f` over `area` as a braille curve in `ink`, with the area under
/// it tinted from `glow` at the curve down to the background at the floor —
/// the shading that makes a drawn shape read as a solid thing. Returns the
/// heights drawn, for a caller that puts a marker on the curve.
pub(crate) fn plot(buf: &mut Buffer, area: Rect, f: &dyn Fn(f64) -> Option<f64>, ink: Style, glow: Option<Color>) -> Vec<Option<f32>> {
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    let ys = sample(dots.dw(), dots.dh(), f);
    if let Some(glow) = glow {
        under_glow(buf, area, &ys, glow);
    }
    dots.curve(&ys, ink, 1);
    dots.blit(buf, area.x, area.y);
    ys
}

/// Tint the cells under a curve, `glow` just below it fading to the
/// background at the bottom of `area`.
pub(crate) fn under_glow(buf: &mut Buffer, area: Rect, ys: &[Option<f32>], glow: Color) {
    let h = usize::from(area.height);
    let bg = crate::theme::bg_val();
    for cx in 0..usize::from(area.width) {
        let pair = (ys.get(cx * 2).copied().flatten(), ys.get(cx * 2 + 1).copied().flatten());
        let y = match pair {
            (Some(a), Some(b)) => a.max(b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => continue,
        };
        let first = (y / 4.0).floor() as usize + 1;
        for cy in first..h {
            // 70% at the curve, nothing at the floor.
            let pct = 70 - 70 * (cy - first) / (h - first).max(1);
            let at = (area.x + cx as u16, area.y + cy as u16);
            if buf.area.contains(at.into()) {
                buf[at].set_bg(crate::theme::blend(bg, glow, pct as u16));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eight dots of a cell are the eight bits, each once.
    #[test]
    fn every_dot_is_its_own_bit() {
        let mut all = 0u8;
        for row in 0..4 {
            for right in [false, true] {
                let bit = braille_bit(row, right);
                assert_eq!(bit.count_ones(), 1);
                assert_eq!(all & bit, 0, "row {row} right {right} repeats a bit");
                all |= bit;
            }
        }
        assert_eq!(all, 0xFF);
        assert_eq!(braille_char(0xFF), '\u{28FF}');
    }

    /// A vertical step is one unbroken line, not two dots with sky between.
    #[test]
    fn a_steep_curve_stays_joined() {
        let mut dots = Dots::new(1, 4);
        dots.curve(&[Some(0.0), Some(15.0)], Style::default(), 1);
        for cy in 0..4 {
            assert!(dots.cell(0, cy).is_some(), "row {cy} of the step is missing");
        }
    }

    /// The stronger ink wins a cell whichever order the dots arrive in.
    #[test]
    fn the_strongest_dot_inks_the_cell() {
        let plain = Style::default().fg(Color::Rgb(1, 1, 1));
        let lit = Style::default().fg(Color::Rgb(9, 9, 9));
        let mut dots = Dots::new(1, 1);
        dots.set(0, 0, lit, 2);
        dots.set(1, 1, plain, 1);
        assert_eq!(dots.cell(0, 0).map(|c| c.1), Some(lit));
    }

    /// Off the canvas is clipped; a gap lifts the pen.
    #[test]
    fn clipped_and_gapped() {
        let mut dots = Dots::new(2, 1);
        dots.set(-1, 0, Style::default(), 1);
        dots.set(4, 0, Style::default(), 1);
        dots.set(0, 4, Style::default(), 1);
        assert!(dots.cell(0, 0).is_none() && dots.cell(1, 0).is_none());
        dots.curve(&[Some(0.0), None, Some(3.0), Some(3.0)], Style::default(), 1);
        // The gap leaves the first cell's right column empty.
        assert_eq!(dots.cell(0, 0).map(|c| c.0), Some(braille_char(braille_bit(0, false))));
    }
}
