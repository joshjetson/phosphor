//! The signal behind a frequency curve — an EQ's, a filter's — as it
//! plays: what comes out of the effect, and dimmer what goes in, on the
//! curve's own axis of 20 Hz to 20 kHz. Where the two part is what the
//! curve is doing to the sound: a boost stands the output over the input,
//! a cut leaves the input showing above it.
//!
//! In a terminal it is the cells' ground, shaded up each column to the
//! level there, so the braille curve stays on top and readable; in a
//! window it is the same levels as shaded bodies with their lines, under
//! the curve. Both read [`Analyser::height_at`] at the same places.

use phosphor_app::analyser::{Analyser, Which};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::pixels::{Ink, Pen};
use crate::theme::{self, blend};

/// The signal to draw behind a curve, and whether what goes in is shown.
#[derive(Clone, Copy)]
pub(crate) struct Behind<'a> {
    pub analyser: &'a Analyser,
    pub with_in: bool,
}

/// How strongly each side tints the ground, in percent toward its colour.
const OUT_PCT: u16 = 34;
const IN_PCT: u16 = 14;

/// Each side, drawn in turn, and its colour: what comes out over what goes
/// in, so where the output stands taller it is the output that is seen.
fn sides(behind: Behind<'_>) -> impl Iterator<Item = (Which, Color, u16)> {
    let out = theme::glow().meter_lo;
    let input = theme::normal_val();
    [(Which::In, input, IN_PCT), (Which::Out, out, OUT_PCT)].into_iter().filter(move |(which, ..)| behind.with_in || *which == Which::Out)
}

/// Where column `x` of a plot `width` wide sits across the axis, as the
/// curves place their columns.
fn across(x: u16, width: u16) -> f64 {
    f64::from(x) / f64::from(width.saturating_sub(1).max(1))
}

/// Shade the ground of `plot`'s cells up to the signal's level in each
/// column, the top cell of a column by how much of it the level covers.
pub(crate) fn tint(buf: &mut Buffer, plot: Rect, behind: Behind<'_>) {
    let rows = f64::from(plot.height);
    for (which, colour, pct) in sides(behind) {
        for x in 0..plot.width {
            let Some(h) = behind.analyser.height_at(which, across(x, plot.width)) else { continue };
            let filled = h * rows;
            for row in 0..plot.height {
                let from_floor = rows - 1.0 - f64::from(row);
                let cover = (filled - from_floor).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let strength = (f64::from(pct) * cover).round() as u16;
                if let Some(cell) = buf.cell_mut((plot.x + x, plot.y + row)) {
                    cell.set_bg(blend(theme::bg_val(), colour, strength));
                }
            }
        }
    }
}

/// The spectrum on its own in `area`, where a pane is too short for the
/// curve it would sit behind: a small terminal still sees what the effect
/// does to the sound.
pub(crate) fn alone(buf: &mut Buffer, area: Rect, behind: Behind<'_>) {
    tint(buf, area, behind);
    crate::pixels::add(buf, area, crate::pixels::Takes::Plot, |pen| {
        super::smooth::plain_ground(pen, area);
        picture(pen, super::smooth::span(area), behind);
    });
}

/// The same levels in a window: each side's body shaded up from the floor
/// and its line over it, the output's the brighter. Drawn on the plain
/// ground, before the curve.
pub(crate) fn picture(pen: &mut Pen, at: crate::pixels::Span4, behind: Behind<'_>) {
    for (which, colour, pct) in sides(behind) {
        let strength = (pct * 4).min(255) as u8;
        let height = |t: f64| behind.analyser.height_at(which, t);
        let fill = (Ink::faded(colour, strength), Ink::faded(colour, strength / 6));
        let line = Ink::faded(colour, if which == Which::Out { 220 } else { 110 });
        pen.curve(at, if which == Which::Out { 1.5 } else { 1.0 }, line, Some(fill), &height);
    }
}
