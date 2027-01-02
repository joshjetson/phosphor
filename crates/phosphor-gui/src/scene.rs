//! The screen's cells turned into what the GPU draws: rectangles of
//! colour and pictures from the atlas, in device pixels.
//!
//! Kept apart from the GPU so a test can build a frame from a known
//! ratatui buffer and read back exactly what would be drawn.

use bytemuck::{Pod, Zeroable};
use ratatui::buffer::Cell;
use ratatui::style::Modifier;
use unicode_width::UnicodeWidthStr;

use crate::atlas::Slot;
use crate::claims::Claim;
use crate::colour::{self, Rgb};
use crate::glyphs::Style;
use crate::grid::CellSize;

/// A plain rectangle of colour.
pub const SOLID: u32 = 0;
/// A picture from the atlas, in the text's colour.
pub const GLYPH: u32 = 1;
/// A box with soft edges: `shape` its outline, `uv` its corners' radius
/// and, when hollow, its line's width.
pub const BOX: u32 = 2;
/// A line with round ends: `shape` its two ends, `uv` its width.
pub const SEGMENT: u32 = 3;
/// Part of a ring: `shape` its middle, radius and width, `uv` the angles
/// it runs clockwise between.
pub const ARC: u32 = 4;
/// A box shaded from `colour` at the top of `shape` to `colour2` at its
/// bottom (left to right when `uv`'s second number is 1), its corners
/// rounded by `uv`'s first number.
pub const GRADIENT: u32 = 5;
/// A soft light round the box `shape`, gone `uv`'s first number of pixels
/// out from it.
pub const GLOW: u32 = 6;
/// A flat-topped, flat-bottomed shape with slanting sides: `shape` the
/// top edge's left and right, then the bottom edge's, `uv` the top's and
/// the bottom's heights; shaded from `colour` at the top to `colour2` at
/// the bottom.
pub const SLANT: u32 = 7;
/// [`SLANT`]'s shape shaded across rather than down: `colour` down its
/// middle, `colour2` at its sides, as light lies on a rod.
pub const ROD: u32 = 8;

/// One rectangle the GPU draws.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Quad {
    pub pos: [f32; 2],
    pub size: [f32; 2],
    /// Where its picture starts in the atlas, for a [`GLYPH`]; a shape's
    /// two numbers, for the others.
    pub uv: [f32; 2],
    pub colour: [u8; 4],
    pub mode: u32,
    /// A shape's outline in device pixels, for the shader to cover
    /// smoothly (see the modes).
    pub shape: [f32; 4],
    /// The second colour of a [`GRADIENT`]; nothing for the rest.
    pub colour2: [u8; 4],
    /// How much light it gives off for the glow, against its colour: the
    /// shader weighs it again by how far that colour stands off the ground.
    pub emit: f32,
}

/// A cell's background: a highlighted cell (the cursor's bar, a chosen
/// tab) glows, and a panel a shade off the ground next to none.
pub const GROUND_LIGHT: f32 = 0.3;
/// Lines, rings and bars: the phosphor itself.
pub const INK_LIGHT: f32 = 1.0;
/// Text: a soft aura, no more — letters lit as strongly as a line fill the
/// gaps between their strokes with light and read as smudged.
pub const TEXT_LIGHT: f32 = 0.3;

/// What the screen is: its cells, row by row.
pub struct Screen<'a> {
    pub cells: &'a [Cell],
    pub cols: u16,
    pub rows: u16,
    pub cell: CellSize,
    /// The window's inside, in device pixels: the last column's and the
    /// last row's backgrounds reach its edges, so the part cell a window's
    /// size leaves over is never a stripe of another colour.
    pub inner: (u32, u32),
}

fn rgba(c: Rgb) -> [u8; 4] {
    [c[0], c[1], c[2], 255]
}

fn solid(x: u32, y: u32, w: u32, h: u32, c: Rgb, emit: f32) -> Quad {
    Quad { pos: [x as f32, y as f32], size: [w as f32, h as f32], uv: [0.0; 2], colour: rgba(c), mode: SOLID, shape: [0.0; 4], colour2: [0; 4], emit }
}

/// The style a cell's picture is drawn in.
pub fn style_of(cell: &Cell) -> Style {
    Style { bold: cell.modifier.contains(Modifier::BOLD), italic: cell.modifier.contains(Modifier::ITALIC) }
}

/// Build the frame into `out`: every background first, then the pictures
/// over the cells they take (`claims`, a cell each, or none at all with no
/// pictures; `pictures`, their quads), then the text, then the cells drawn
/// over since their picture was made, whole, then underlines and
/// strike-throughs over everything. `glyph` finds (or draws) a symbol's
/// picture: the symbol, its style, how many cells wide.
pub fn build(screen: &Screen, claims: &[Claim], pictures: &[Quad], mut glyph: impl FnMut(&str, Style, u32) -> Option<Slot>, out: &mut Vec<Quad>) {
    out.clear();
    let Screen { cells, cols, rows, cell, inner } = *screen;
    let (cols, rows) = (cols as usize, rows as usize);
    let (cw, ch) = (cell.w, cell.h);
    let at = |x: usize, y: usize| &cells[y * cols + x];
    let claim = |x: usize, y: usize| claims.get(y * cols + x).copied().unwrap_or(Claim::Free);
    // A taken cell stands on its picture's ground, where it has one.
    let ground = |x: usize, y: usize| match claim(x, y) {
        Claim::Taken(Some(ground)) => ground,
        _ => colour::resolve(at(x, y)).1,
    };

    // Backgrounds, a run of one colour along a row at a time.
    for y in 0..rows {
        let top = y as u32 * ch;
        let height = if y + 1 == rows { inner.1.max(top + ch) - top } else { ch };
        let mut x = 0;
        while x < cols {
            let bg = ground(x, y);
            let mut end = x + 1;
            while end < cols && ground(end, y) == bg {
                end += 1;
            }
            let left = x as u32 * cw;
            let right = if end == cols { inner.0.max(end as u32 * cw) } else { end as u32 * cw };
            out.push(solid(left, top, right - left, height, bg, GROUND_LIGHT));
            x = end;
        }
    }

    out.extend_from_slice(pictures);

    // Text, and the lines under and through it; the cells drawn over since
    // their picture was made go on after all the text, whole.
    let mut lines = Vec::new();
    let mut over = Vec::new();
    let thick = (ch / 16).max(1);
    for y in 0..rows {
        let mut x = 0;
        while x < cols {
            let c = at(x, y);
            let symbol = c.symbol();
            let wide = (symbol.width() as u32).clamp(1, 2).min((cols - x) as u32);
            let (fg, bg) = colour::resolve(c);
            let (left, top) = (x as u32 * cw, y as u32 * ch);
            let claim = claim(x, y);
            let into = if claim == Claim::Over { &mut over } else { &mut *out };
            if claim == Claim::Over {
                into.push(solid(left, top, wide * cw, ch, bg, GROUND_LIGHT));
            }
            if !symbol.is_empty() && symbol != " " && !matches!(claim, Claim::Taken(_)) {
                if let Some(slot) = glyph(symbol, style_of(c), wide) {
                    into.push(Quad {
                        pos: [left as f32, top as f32],
                        size: [slot.w as f32, slot.h as f32],
                        uv: [slot.x as f32, slot.y as f32],
                        colour: rgba(fg),
                        mode: GLYPH,
                        shape: [0.0; 4],
                        colour2: [0; 4],
                        emit: TEXT_LIGHT,
                    });
                }
            }
            let width = wide * cw;
            if c.modifier.contains(Modifier::UNDERLINED) {
                lines.push(solid(left, top + (cell.baseline + thick).min(ch - thick), width, thick, fg, INK_LIGHT));
            }
            if c.modifier.contains(Modifier::CROSSED_OUT) {
                lines.push(solid(left, top + cell.baseline.saturating_sub(ch * 3 / 10), width, thick, fg, INK_LIGHT));
            }
            // A wide symbol covers the cell after it, whatever that holds.
            x += wide as usize;
        }
    }
    out.append(&mut over);
    out.append(&mut lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::style::{Color, Style as Look};

    const CELL: CellSize = CellSize { w: 8, h: 18, baseline: 14 };

    /// A fake atlas: every symbol's slot is its place in the order asked.
    fn atlas() -> impl FnMut(&str, Style, u32) -> Option<Slot> {
        let mut seen: Vec<(String, Style, u32)> = Vec::new();
        move |s, style, wide| {
            let key = (s.to_string(), style, wide);
            let i = seen.iter().position(|k| *k == key).unwrap_or_else(|| {
                seen.push(key);
                seen.len() - 1
            });
            Some(Slot { x: i as u32 * 16, y: 0, w: CELL.w * wide, h: CELL.h })
        }
    }

    fn frame(buffer: &Buffer, inner: (u32, u32)) -> Vec<Quad> {
        let screen = Screen { cells: &buffer.content, cols: buffer.area.width, rows: buffer.area.height, cell: CELL, inner };
        let mut out = Vec::new();
        build(&screen, &[], &[], atlas(), &mut out);
        out
    }

    /// A picture goes over the backgrounds and under the text: a taken
    /// cell's symbol is not drawn and it stands on the picture's ground, a
    /// free one's text is drawn over the picture, and a cell drawn over
    /// since goes on last, whole.
    #[test]
    fn pictures_go_between_the_grounds_and_the_text() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 3, 1));
        buffer.set_string(0, 0, "\u{2801}7m", Look::default().fg(Color::Rgb(9, 9, 9)).bg(Color::Rgb(1, 1, 1)));
        let screen = Screen { cells: &buffer.content, cols: 3, rows: 1, cell: CELL, inner: (24, 18) };
        let picture = Quad { pos: [0.0; 2], size: [24.0, 18.0], uv: [0.0; 2], colour: [5, 5, 5, 255], mode: BOX, shape: [0.0, 0.0, 24.0, 18.0], colour2: [0; 4], emit: 1.0 };
        let claims = [Claim::Taken(Some([7, 7, 7])), Claim::Free, Claim::Over];
        let mut out = Vec::new();
        build(&screen, &claims, &[picture], atlas(), &mut out);
        let kinds: Vec<_> = out.iter().map(|q| (q.mode, q.pos[0])).collect();
        assert_eq!(kinds, vec![(SOLID, 0.0), (SOLID, 8.0), (BOX, 0.0), (GLYPH, 8.0), (SOLID, 16.0), (GLYPH, 16.0)]);
        assert_eq!(out[0].colour, [7, 7, 7, 255], "the taken cell on the picture's ground");
    }

    /// A known screen, drawn: the runs of background, then each letter at
    /// its own cell in its own colour.
    #[test]
    fn a_known_buffer_draws_exactly_these_quads() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 2));
        let red = Color::Rgb(200, 10, 10);
        let navy = Color::Rgb(0, 0, 80);
        buffer.set_string(0, 0, "ab", Look::default().fg(red).bg(navy));
        buffer.set_string(1, 1, "│", Look::default().fg(Color::Rgb(1, 2, 3)));
        let quads = frame(&buffer, (32, 36));
        let solids: Vec<_> = quads.iter().filter(|q| q.mode == SOLID).map(|q| (q.pos, q.size, q.colour)).collect();
        assert_eq!(
            solids,
            vec![
                ([0.0, 0.0], [16.0, 18.0], [0, 0, 80, 255]),
                ([16.0, 0.0], [16.0, 18.0], [0, 0, 0, 255]),
                ([0.0, 18.0], [32.0, 18.0], [0, 0, 0, 255]),
            ]
        );
        let glyphs: Vec<_> = quads.iter().filter(|q| q.mode == GLYPH).map(|q| (q.pos, q.uv, q.colour)).collect();
        assert_eq!(
            glyphs,
            vec![
                ([0.0, 0.0], [0.0, 0.0], [200, 10, 10, 255]),
                ([8.0, 0.0], [16.0, 0.0], [200, 10, 10, 255]),
                ([8.0, 18.0], [32.0, 0.0], [1, 2, 3, 255]),
            ]
        );
        assert!(quads.iter().take(3).all(|q| q.mode == SOLID), "backgrounds go first");
    }

    /// The window's part cell at the right and the bottom takes the colour
    /// of the cells beside it.
    #[test]
    fn the_edges_reach_the_window() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 2));
        buffer.set_style(buffer.area, Look::default().bg(Color::Rgb(9, 9, 9)));
        let quads = frame(&buffer, (21, 41));
        assert_eq!(quads[0].size, [21.0, 18.0]);
        assert_eq!(quads[1].pos, [0.0, 18.0]);
        assert_eq!(quads[1].size, [21.0, 23.0]);
    }

    #[test]
    fn a_wide_symbol_covers_two_cells() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 4, 1));
        buffer.set_string(0, 0, "漢x", Look::default());
        let glyphs: Vec<_> = frame(&buffer, (32, 18)).into_iter().filter(|q| q.mode == GLYPH).collect();
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0].size, [16.0, 18.0]);
        assert_eq!(glyphs[1].pos, [16.0, 0.0]);
    }

    #[test]
    fn modifiers_reach_the_picture_and_the_lines() {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 1));
        let look = Look::default().fg(Color::Rgb(5, 5, 5)).bg(Color::Rgb(50, 50, 50));
        buffer.set_string(0, 0, "a", look.add_modifier(Modifier::REVERSED | Modifier::UNDERLINED));
        let quads = frame(&buffer, (16, 18));
        let glyph = quads.iter().find(|q| q.mode == GLYPH).unwrap();
        assert_eq!(glyph.colour, [50, 50, 50, 255], "reversed: the text takes the background");
        assert_eq!(quads[0].colour, [5, 5, 5, 255]);
        let underline = quads.last().unwrap();
        assert_eq!((underline.mode, underline.size), (SOLID, [8.0, 1.0]));
        assert!(underline.pos[1] > CELL.baseline as f32);
        assert_eq!(style_of(&buffer.content[0]), Style::default());
    }
}
