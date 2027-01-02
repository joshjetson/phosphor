//! Dot-matrix digits for the big position display, and the letters of a
//! chord's name for the Tonnetz: a 5×7 LED font drawn in braille, two text
//! rows tall and three cells a glyph — a hardware display's look out of
//! nothing a terminal over SSH cannot show.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};

use super::plot::Dots;

/// The glyph for a character, seven rows of five dots, or `None` for one
/// the font does not have.
fn glyph(ch: char) -> Option<[u8; 7]> {
    // Each row is five bits, the leftmost dot the highest.
    Some(match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        // The letters a chord's name is written with, for the Tonnetz's
        // big chord: the seven roots, the accidentals, the slash, and the
        // lower-case of "maj" and "m".
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        'b' => [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        'm' => [0, 0, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001],
        'a' => [0, 0, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
        'j' => [0b00010, 0, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
        // And the colours the layers add: add9, sus2, sus4.
        'd' => [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111],
        's' => [0, 0, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
        'u' => [0, 0, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
        // And the chord knob's marks: B°, C°7, Bø7, C+.
        '\u{00b0}' => [0b01100, 0b10010, 0b10010, 0b01100, 0, 0, 0],
        '\u{00f8}' => [0, 0b00001, 0b01110, 0b10011, 0b10101, 0b11001, 0b01110],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        _ => return None,
    })
}

/// How many cells `text` takes: three a glyph, one for anything else
/// (`.` and `:` are drawn, other characters are a gap).
#[must_use]
pub(crate) fn led_width(text: &str) -> u16 {
    text.chars().map(|c| if glyph(c).is_some() { 3 } else { 1 }).sum()
}

/// Draw `text` two rows tall with its top left at `(x, y)`, ink only.
/// Returns the width used.
pub(crate) fn led(buf: &mut Buffer, x: u16, y: u16, text: &str, fg: Color) -> u16 {
    let width = led_width(text);
    let mut dots = Dots::new(usize::from(width), 2);
    let ink = Style::default().fg(fg);
    each_dot(text, |dx, dy| dots.set(dx, dy, ink, 1));
    dots.blit(buf, x, y);
    // In a window, each dot a round lamp where its braille dot is, so the
    // digits read as a lit dot-matrix display rather than printed dots.
    crate::pixels::add(buf, ratatui::layout::Rect::new(x, y, width, 2), crate::pixels::Takes::Braille, |pen| {
        let (left, top) = (f32::from(x), f32::from(y));
        each_dot(text, |dx, dy| {
            let (cx, cy) = (left + (dx as f32 + 0.5) / 2.0, top + (dy as f32 + 0.5) / 4.0);
            pen.shape(crate::pixels::Shape::Dot { x: cx, y: cy, size: 2.4, ink: crate::pixels::Ink::solid(fg) });
        });
    });
    width
}

/// Every dot `text` lights, in braille dots across and down from its top
/// left: the one layout the cells and a window's lamps are both drawn from.
fn each_dot(text: &str, mut dot: impl FnMut(i32, i32)) {
    let mut dx = 0i32;
    for ch in text.chars() {
        if let Some(rows) = glyph(ch) {
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..5 {
                    if bits & (0b10000 >> col) != 0 {
                        // One dot of headroom above, so a row of text over
                        // the display does not touch it.
                        dot(dx + col, row as i32 + 1);
                    }
                }
            }
            dx += 6;
        } else {
            match ch {
                '.' => dot(dx, 7),
                ':' => {
                    dot(dx, 3);
                    dot(dx, 6);
                }
                _ => {}
            }
            dx += 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    /// Bar 17, beat 3, sixteenth 2: three cells a digit, one a point.
    #[test]
    fn a_position_is_as_wide_as_it_says() {
        assert_eq!(led_width("17.3.2"), 3 * 4 + 2);
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 2));
        assert_eq!(led(&mut buf, 0, 0, "17.3.2", Color::Rgb(9, 9, 9)), 14);
        assert!(buf.content.iter().any(|c| c.symbol() != " "));
    }

    /// Every digit is a different picture.
    #[test]
    fn every_digit_is_its_own_glyph() {
        let glyphs: Vec<_> = ('0'..='9').map(|c| glyph(c).unwrap()).collect();
        for (i, a) in glyphs.iter().enumerate() {
            for b in &glyphs[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
