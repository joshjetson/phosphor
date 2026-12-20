//! One circle: a ring of braille dots that drains clockwise from the top
//! as its loop plays, the words inside it, and its name under it.
//!
//! A character cell is about twice as tall as it is wide and holds two
//! dots across and four down, so a ring `w` cells wide and `w / 2` rows
//! tall is round. Each size's ring is worked out once — its dots, and how
//! far round each one sits — and every frame only lights them: a few
//! hundred stores a circle, whatever the size.

use std::sync::OnceLock;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use crate::ui::kit::plot::{braille_bit, braille_char};
use crate::ui::kit::put_str;

/// The sizes a circle is drawn at: the ring's cells across and rows down.
/// The grid picks the largest at which every circle fits.
pub(super) const SIZES: [(u16, u16); 4] = [(6, 3), (12, 6), (16, 8), (20, 10)];

/// The most cells a ring takes, at the largest size.
const MOST_CELLS: usize = 20 * 10;

/// One dot of a ring: its cell, its bit in that cell, and how far round
/// the ring it is — 0 at the top, rising clockwise to 1.
#[derive(Clone, Copy)]
struct Dot {
    cell: u16,
    bit: u8,
    round: f32,
}

/// The ring of each size, made the first time it is drawn.
fn ring(size: usize) -> &'static [Dot] {
    static RINGS: OnceLock<[Vec<Dot>; SIZES.len()]> = OnceLock::new();
    &RINGS.get_or_init(|| std::array::from_fn(|i| make_ring(SIZES[i])))[size]
}

fn make_ring((w, h): (u16, u16)) -> Vec<Dot> {
    let (dw, dh) = (f32::from(w) * 2.0, f32::from(h) * 4.0);
    let centre = ((dw - 1.0) / 2.0, (dh - 1.0) / 2.0);
    let radius = dw.min(dh) / 2.0 - 0.5;
    // The larger rings two dots thick, so they read from across a room.
    let radii: &[f32] = if w >= 10 { &[radius, radius - 1.0] } else { &[radius] };
    let steps = (dw * 8.0) as usize;
    let mut dots: Vec<Dot> = Vec::new();
    for &r in radii {
        for i in 0..steps {
            let round = i as f32 / steps as f32;
            let a = round * std::f32::consts::TAU;
            let (x, y) = ((centre.0 + r * a.sin()).round(), (centre.1 - r * a.cos()).round());
            if x < 0.0 || y < 0.0 || x >= dw || y >= dh {
                continue;
            }
            let (x, y) = (x as u16, y as u16);
            let cell = (y / 4) * w + x / 2;
            let bit = braille_bit(usize::from(y % 4), x % 2 == 1);
            if !dots.iter().any(|d| d.cell == cell && d.bit == bit) {
                dots.push(Dot { cell, bit, round });
            }
        }
    }
    dots
}

/// How a ring is lit.
pub(super) struct Ink {
    /// The lit part's colour, and the rest's.
    pub lit: Color,
    pub unlit: Color,
    /// The ring is lit from this far round to the top: 0 lights all of it,
    /// a loop's phase lights what it has left.
    pub from: f32,
}

/// Draw ring `size` with its top left at `x`, `y`.
pub(super) fn draw_ring(buf: &mut Buffer, (x, y): (u16, u16), size: usize, ink: &Ink) {
    let (w, _) = SIZES[size];
    let mut bits = [0u8; MOST_CELLS];
    let mut lit = [false; MOST_CELLS];
    for dot in ring(size) {
        let i = usize::from(dot.cell);
        bits[i] |= dot.bit;
        lit[i] |= dot.round >= ink.from;
    }
    for (i, (&b, &on)) in bits.iter().zip(&lit).enumerate().take(ring_cells(size)) {
        if b == 0 {
            continue;
        }
        let (cx, cy) = (x + i as u16 % w, y + i as u16 / w);
        if buf.area.contains((cx, cy).into()) {
            let fg = if on { ink.lit } else { ink.unlit };
            buf[(cx, cy)].set_char(braille_char(b)).set_fg(fg);
        }
    }
}

fn ring_cells(size: usize) -> usize {
    let (w, h) = SIZES[size];
    usize::from(w) * usize::from(h)
}

/// Words centred on row `row` of ring `size` at `x`, `y`, cut to the room
/// inside it.
pub(super) fn words_in(buf: &mut Buffer, (x, y): (u16, u16), size: usize, row: u16, text: &str, style: Style) {
    let (w, h) = SIZES[size];
    if row >= h {
        return;
    }
    // The ring's width inside it at this row's middle, in whole cells
    // either side of the centre — clear of the cells its dots touch.
    let (dw, dh) = (f32::from(w) * 2.0, f32::from(h) * 4.0);
    let inner = dw.min(dh) / 2.0 - if w >= 10 { 3.0 } else { 1.5 };
    let dy = f32::from(row) * 4.0 + 1.5 - (dh - 1.0) / 2.0;
    let half = (inner * inner - dy * dy).max(0.0).sqrt();
    let room = ((half / 2.0).floor() * 2.0) as usize;
    let text = phosphor_app::state::elide_right(text, room);
    let len = text.chars().count() as u16;
    let at = x + (w - len) / 2;
    put_str(buf, at, y + row, &text, style.add_modifier(Modifier::BOLD));
}
