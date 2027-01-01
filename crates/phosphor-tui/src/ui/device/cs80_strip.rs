//! The CS-80's ribbon and keys, along the bottom of its face.
//!
//! One row of ribbon over a three-row band of keys: the ribbon bends from
//! wherever it is first touched, and a key held and dragged up is pressed
//! harder (see `app::mouse_cs80`). Drawn only where the face has the room
//! — a pane at least [`MIN_HEIGHT`] rows tall — so the smallest terminal
//! keeps every row for the knobs.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;

use crate::theme;
use crate::ui::hit::{HitMap, KeyRoom, Target};
use crate::ui::keyboard::{KeyPaint, Shape, MARGIN};
use crate::ui::kit::put_str;

/// The rows the strip takes: the ribbon, then the keys.
pub(super) const ROWS: u16 = 1 + KEYS.rows as u16;

/// The face's height below which the strip is not drawn: the clip view's
/// share of a 40-row screen has room for the knobs, a smaller picture and
/// the strip; a shorter face keeps every row for the knobs.
pub(super) const MIN_HEIGHT: u16 = 16;

/// The keys' shape: the sampler's band, three rows tall.
const KEYS: Shape = Shape::band(3);

/// The CS-80's 61 keys, C2 to C7.
const LOWEST: u8 = 36;
const HIGHEST: u8 = 96;

/// The key the window is centred on when the band is too narrow for all
/// 61: middle C.
const CENTRE: u8 = 60;

/// Whether a face `height` rows tall has room for the strip.
pub(super) fn fits(height: u16) -> bool {
    height >= MIN_HEIGHT
}

/// Draw the strip into `area` (its last [`ROWS`] rows) and say where the
/// ribbon and each key are.
pub(super) fn draw(buf: &mut Buffer, area: Rect, hits: &mut HitMap) {
    let ribbon = Rect { height: 1, ..area };
    let label = "ribbon ";
    put_str(buf, ribbon.x + MARGIN as u16, ribbon.y, label, theme::dim());
    let start = ribbon.x + (MARGIN + label.len()) as u16;
    let width = ribbon.right().saturating_sub(start + MARGIN as u16);
    put_str(buf, start, ribbon.y, &"\u{2550}".repeat(usize::from(width)), theme::amber());
    let track = Rect { x: start, width, ..ribbon };
    hits.add(track, Target::Ribbon);
    ribbon_picture(buf, track);

    let keys = Rect { y: area.y + 1, height: KEYS.rows as u16, ..area };
    let lo = KEYS.window_lo(LOWEST, HIGHEST, usize::from(keys.width), CENTRE, CENTRE);
    let lines: Vec<Line<'static>> = KEYS.draw(lo, HIGHEST, usize::from(keys.width), KeyPaint::plain);
    for (row, line) in lines.iter().enumerate() {
        buf.set_line(keys.x, keys.y + row as u16, line, keys.width);
    }
    crate::ui::keyboard_px::picture(buf, keys, KEYS, (lo, HIGHEST), KeyPaint::plain);
    KEYS.register(lo, HIGHEST, keys, hits, |note| Target::PianoKey(KeyRoom::Face, note));
}

/// The ribbon in a window: a slim metal strip in the ribbon's amber, lit
/// faintly round its edge, where the terminal draws its double line.
fn ribbon_picture(buf: &Buffer, track: Rect) {
    use crate::pixels::{self, Ink, Shape, Takes};
    pixels::add(buf, track, Takes::Marks(&['\u{2550}']), |pen| {
        let amber = theme::amber_val();
        let (x0, x1, mid) = (f32::from(track.x), f32::from(track.right()), f32::from(track.y) + 0.5);
        let at = [x0 + 0.2, mid - 0.16, x1 - 0.2, mid + 0.16];
        pen.shape(Shape::Glow { at, soft: 5.0, ink: Ink::faded(amber, 40) });
        pen.shape(Shape::Shade { at, round: 3.0, top: Ink::faded(amber, 120), bottom: Ink::faded(amber, 40) });
        pen.shape(Shape::Box { at, inset: 0.0, round: 3.0, hollow: 1.0, ink: Ink::solid(amber) });
    });
}
