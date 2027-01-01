//! Box drawing (U+2500–U+257F), drawn to the cell's pixels.
//!
//! Every line is placed by the same rule — centred in the cell, one
//! thickness for light and one for heavy at each size — so a border's
//! corner meets its edges and a line runs on into the next cell without a
//! step or a gap. The double-line junctions, which Phosphor never draws,
//! are left to the font; the two straight double lines are drawn here.

use crate::sprites::{split, Bitmap};

/// What runs from the middle of a cell to one of its edges.
const NONE: u8 = 0;
const LIGHT: u8 = 1;
const HEAVY: u8 = 2;
const DOUBLE: u8 = 3;

/// U+2500 to U+254B, each as its arms: up, right, down, left. The dashed
/// lines among them (2504–250B) are drawn apart and their rows unused.
const ARMS: [[u8; 4]; 0x4c] = [
    [0, 1, 0, 1], [0, 2, 0, 2], [1, 0, 1, 0], [2, 0, 2, 0], // ─ ━ │ ┃
    [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], [0; 4], // dashes
    [0, 1, 1, 0], [0, 2, 1, 0], [0, 1, 2, 0], [0, 2, 2, 0], // ┌ ┍ ┎ ┏
    [0, 0, 1, 1], [0, 0, 1, 2], [0, 0, 2, 1], [0, 0, 2, 2], // ┐ ┑ ┒ ┓
    [1, 1, 0, 0], [1, 2, 0, 0], [2, 1, 0, 0], [2, 2, 0, 0], // └ ┕ ┖ ┗
    [1, 0, 0, 1], [1, 0, 0, 2], [2, 0, 0, 1], [2, 0, 0, 2], // ┘ ┙ ┚ ┛
    [1, 1, 1, 0], [1, 2, 1, 0], [2, 1, 1, 0], [1, 1, 2, 0], // ├ ┝ ┞ ┟
    [2, 1, 2, 0], [2, 2, 1, 0], [1, 2, 2, 0], [2, 2, 2, 0], // ┠ ┡ ┢ ┣
    [1, 0, 1, 1], [1, 0, 1, 2], [2, 0, 1, 1], [1, 0, 2, 1], // ┤ ┥ ┦ ┧
    [2, 0, 2, 1], [2, 0, 1, 2], [1, 0, 2, 2], [2, 0, 2, 2], // ┨ ┩ ┪ ┫
    [0, 1, 1, 1], [0, 1, 1, 2], [0, 2, 1, 1], [0, 2, 1, 2], // ┬ ┭ ┮ ┯
    [0, 1, 2, 1], [0, 1, 2, 2], [0, 2, 2, 1], [0, 2, 2, 2], // ┰ ┱ ┲ ┳
    [1, 1, 0, 1], [1, 1, 0, 2], [1, 2, 0, 1], [1, 2, 0, 2], // ┴ ┵ ┶ ┷
    [2, 1, 0, 1], [2, 1, 0, 2], [2, 2, 0, 1], [2, 2, 0, 2], // ┸ ┹ ┺ ┻
    [1, 1, 1, 1], [1, 1, 1, 2], [1, 2, 1, 1], [1, 2, 1, 2], // ┼ ┽ ┾ ┿
    [2, 1, 1, 1], [1, 1, 2, 1], [2, 1, 2, 1], [2, 1, 1, 2], // ╀ ╁ ╂ ╃
    [2, 2, 1, 1], [1, 1, 2, 2], [1, 2, 2, 1], [2, 2, 1, 2], // ╄ ╅ ╆ ╇
    [1, 2, 2, 2], [2, 1, 2, 2], [2, 2, 2, 1], [2, 2, 2, 2], // ╈ ╉ ╊ ╋
];

/// The halves and the mixed halves, U+2574 to U+257F.
const HALVES: [[u8; 4]; 12] = [
    [0, 0, 0, 1], [1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], // ╴ ╵ ╶ ╷
    [0, 0, 0, 2], [2, 0, 0, 0], [0, 2, 0, 0], [0, 0, 2, 0], // ╸ ╹ ╺ ╻
    [0, 2, 0, 1], [1, 0, 2, 0], [0, 1, 0, 2], [2, 0, 1, 0], // ╼ ╽ ╾ ╿
];

/// The thickness of a light line in a cell `w` wide: one pixel at an
/// ordinary size, more as the cell grows.
fn light(w: u32) -> u32 {
    ((w + 4) / 8).max(1)
}

fn thickness(weight: u8, w: u32) -> u32 {
    match weight {
        NONE => 0,
        HEAVY => light(w) * 2,
        _ => light(w),
    }
}

/// Where a line `t` thick starts, centred across `len`.
fn start(len: u32, t: u32) -> u32 {
    len.saturating_sub(t) / 2
}

/// A box-drawing character at `w`×`h`, or `None` to leave it to the font.
pub fn box_drawing(c: char, w: u32, h: u32) -> Option<Bitmap> {
    let code = c as u32;
    let mut b = Bitmap::new(w, h);
    match code {
        0x2504..=0x250b => dashes(&mut b, code - 0x2504),
        0x254c..=0x254f => dashes(&mut b, code - 0x254c + 8),
        0x2500..=0x254b => arms(&mut b, ARMS[(code - 0x2500) as usize]),
        0x2550 => arms(&mut b, [0, DOUBLE, 0, DOUBLE]),
        0x2551 => arms(&mut b, [DOUBLE, 0, DOUBLE, 0]),
        0x256d..=0x2570 => arc(&mut b, code - 0x256d),
        0x2571..=0x2573 => diagonal(&mut b, code - 0x2571),
        0x2574..=0x257f => arms(&mut b, HALVES[(code - 0x2574) as usize]),
        _ => return None,
    }
    Some(b)
}

/// Lines from the middle to the edges. Each arm reaches back across the
/// lines it meets, so a corner or a tee closes with no notch.
fn arms(b: &mut Bitmap, [up, right, down, left]: [u8; 4]) {
    let (w, h) = (b.w, b.h);
    let across = |a: u8, c: u8| thickness(a, w).max(thickness(c, w));
    // How wide the vertical lines are where the horizontal ones meet them,
    // and the other way about; a lone half line stops at the middle.
    let v = across(up, down);
    let hz = across(left, right);
    for (weight, horizontal, toward_end) in [(up, false, false), (right, true, true), (down, false, true), (left, true, false)] {
        if weight == NONE {
            continue;
        }
        let t = thickness(weight, w);
        if horizontal {
            let meet = if v > 0 { v } else { t };
            let (x0, x1) = if toward_end { (start(w, meet), w) } else { (0, start(w, meet) + meet) };
            rails(b, weight, t, h, |b, y0, y1| b.fill((x0, y0), (x1, y1), 255));
        } else {
            let meet = if hz > 0 { hz } else { t };
            let (y0, y1) = if toward_end { (start(h, meet), h) } else { (0, start(h, meet) + meet) };
            rails(b, weight, t, w, |b, x0, x1| b.fill((x0, y0), (x1, y1), 255));
        }
    }
}

/// One line `t` thick centred across `len`, or a double's two rails with
/// a line's width between them.
fn rails(b: &mut Bitmap, weight: u8, t: u32, len: u32, mut draw: impl FnMut(&mut Bitmap, u32, u32)) {
    if weight == DOUBLE {
        let first = start(len, 3 * t);
        draw(b, first, first + t);
        draw(b, first + 2 * t, first + 3 * t);
    } else {
        let s = start(len, t);
        draw(b, s, s + t);
    }
}

/// The dashed lines: 2504–250B are triple and quadruple dashes, light and
/// heavy, across then down; `8..` are 254C–254F, the double dashes.
fn dashes(b: &mut Bitmap, which: u32) {
    let (w, h) = (b.w, b.h);
    let (parts, heavy, down) = match which {
        0..=3 => (3, which % 2 == 1, which >= 2),
        4..=7 => (4, which % 2 == 1, which >= 6),
        _ => (2, which % 2 == 1, which >= 10),
    };
    let t = thickness(if heavy { HEAVY } else { LIGHT }, w);
    let len = if down { h } else { w };
    for i in 0..parts {
        let (a, z) = (split(len, i, parts), split(len, i + 1, parts));
        let gap = ((z - a) / 3).max(1);
        let (a, z) = (a + gap / 2, z - (gap - gap / 2));
        if down {
            let x = start(w, t);
            b.fill((x, a), (x + t, z), 255);
        } else {
            let y = start(h, t);
            b.fill((a, y), (z, y + t), 255);
        }
    }
}

/// The rounded corners ╭ ╮ ╯ ╰: a quarter circle between the two lines'
/// own centres, then the lines straight on to the edges — so the curve
/// meets the same pixels an ordinary line in the next cell uses.
fn arc(b: &mut Bitmap, which: u32) {
    let (w, h) = (b.w, b.h);
    let t = light(w);
    let (x0, y0) = (start(w, t), start(h, t));
    let (cx, cy) = (x0 as f32 + t as f32 / 2.0, y0 as f32 + t as f32 / 2.0);
    // Which way the two arms go: right or left, down or up.
    let (east, south) = match which {
        0 => (true, true),
        1 => (false, true),
        2 => (false, false),
        _ => (true, false),
    };
    let r = (if east { w as f32 - cx } else { cx }).min(if south { h as f32 - cy } else { cy });
    let ox = if east { cx + r } else { cx - r };
    let oy = if south { cy + r } else { cy - r };
    let half = t as f32 / 2.0;
    b.paint(|x, y| {
        let in_quarter = (if east { x <= ox } else { x >= ox }) && (if south { y <= oy } else { y >= oy });
        in_quarter && (((x - ox).powi(2) + (y - oy).powi(2)).sqrt() - r).abs() <= half
    });
    let (ry, rx) = (oy.round() as u32, ox.round() as u32);
    if south {
        b.fill((x0, ry), (x0 + t, h), 255);
    } else {
        b.fill((x0, 0), (x0 + t, ry), 255);
    }
    if east {
        b.fill((rx, y0), (w, y0 + t), 255);
    } else {
        b.fill((0, y0), (rx, y0 + t), 255);
    }
}

/// ╱ ╲ ╳: corner to corner.
fn diagonal(b: &mut Bitmap, which: u32) {
    let (w, h) = (b.w as f32, b.h as f32);
    let half = light(b.w) as f32 / 2.0 + 0.15;
    let len = (w * w + h * h).sqrt();
    // Distance from the line through (0, 0) and (w, h), and from the one
    // through (w, 0) and (0, h).
    let falling = move |x: f32, y: f32| (h * x - w * y).abs() / len <= half;
    let rising = move |x: f32, y: f32| (h * x + w * y - w * h).abs() / len <= half;
    match which {
        0 => b.paint(rising),
        1 => b.paint(falling),
        _ => b.paint(|x, y| rising(x, y) || falling(x, y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_covered(b: &Bitmap, x: u32) -> Vec<u32> {
        (0..b.h).filter(|&y| b.at(x, y) == 255).collect()
    }

    fn cols_covered(b: &Bitmap, y: u32) -> Vec<u32> {
        (0..b.w).filter(|&x| b.at(x, y) == 255).collect()
    }

    /// A horizontal line reaches both edges on the same rows in every
    /// character that has one, so a border runs on without a step.
    #[test]
    fn horizontal_lines_meet_their_neighbours() {
        for (w, h) in [(8, 18), (16, 35), (9, 19)] {
            let line = box_drawing('─', w, h).unwrap();
            let rows = rows_covered(&line, 0);
            assert_eq!(rows, rows_covered(&line, w - 1));
            for c in ['┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼', '╭', '╮', '╯', '╰'] {
                let b = box_drawing(c, w, h).unwrap();
                let edge = if rows_covered(&b, 0).is_empty() { w - 1 } else { 0 };
                assert_eq!(rows_covered(&b, edge), rows, "{c} at {w}x{h}");
            }
        }
    }

    /// ...and a vertical line the same, top and bottom.
    #[test]
    fn vertical_lines_meet_their_neighbours() {
        for (w, h) in [(8, 18), (16, 35), (9, 19)] {
            let line = box_drawing('│', w, h).unwrap();
            let cols = cols_covered(&line, 0);
            assert_eq!(cols, cols_covered(&line, h - 1));
            for c in ['┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼', '╭', '╮', '╯', '╰'] {
                let b = box_drawing(c, w, h).unwrap();
                let edge = if cols_covered(&b, 0).is_empty() { h - 1 } else { 0 };
                assert_eq!(cols_covered(&b, edge), cols, "{c} at {w}x{h}");
            }
        }
    }

    /// A corner is closed: the pixel where its two lines cross is covered.
    #[test]
    fn corners_close() {
        let (w, h) = (8, 18);
        let t = light(w);
        let (x, y) = (start(w, t), start(h, t));
        for c in ['┌', '┐', '└', '┘', '┼'] {
            assert_eq!(box_drawing(c, w, h).unwrap().at(x, y), 255, "{c}");
        }
    }

    #[test]
    fn heavy_is_thicker_and_double_is_two_rails() {
        let (w, h) = (16, 35);
        assert!(rows_covered(&box_drawing('━', w, h).unwrap(), 0).len() > rows_covered(&box_drawing('─', w, h).unwrap(), 0).len());
        let double = rows_covered(&box_drawing('═', w, h).unwrap(), 0);
        let light = light(w) as usize;
        assert_eq!(double.len(), 2 * light);
        assert!(double[light] - double[light - 1] > 1, "a gap between the rails");
    }

    #[test]
    fn dashes_have_gaps() {
        let b = box_drawing('┄', 16, 35).unwrap();
        let row = start(35, light(16));
        let on = cols_covered(&b, row).len();
        assert!(on > 8 && on < 16, "{on} of 16 covered");
        let down = box_drawing('┊', 16, 35).unwrap();
        assert!(rows_covered(&down, start(16, light(16))).len() < 35);
    }

    #[test]
    fn double_junctions_are_the_fonts() {
        assert!(box_drawing('╔', 8, 18).is_none());
        assert!(box_drawing('a', 8, 18).is_none());
        assert!(box_drawing('╱', 8, 18).is_some());
    }
}
