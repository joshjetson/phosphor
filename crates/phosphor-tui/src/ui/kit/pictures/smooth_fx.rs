//! The effects' pictures in full resolution, for a window: the
//! compressor's transfer curve over its unity line with the threshold a
//! handle and the live input a light, the gain it has been taking off
//! hanging from the top, the delay's repeats as rounded bars, the tape's
//! loop, the reverb's decay. Each from the same arithmetic the braille was
//! drawn from, handed over by the picture that drew it.

use ratatui::layout::Rect;
use ratatui::style::Color;

use super::smooth::{body, handle, level_line, light, plain_ground, row_middle, span, upright, x_of, y_of};
use crate::pixels::{Ink, Pen, Shape};
use crate::theme::{self, blend, lighten};

/// What the transfer curve's cells were drawn from.
pub(crate) struct Transfer<'a> {
    pub plot: Rect,
    /// The level lines' heights, 0..1 up, where the cells label them.
    pub levels: &'a [f64],
    /// The threshold across, 0..1, where there is room to mark it.
    pub threshold: Option<f64>,
    pub curve: &'a dyn Fn(f64) -> Option<f64>,
    /// The live input across and its output up, where there is one.
    pub live: Option<(f64, f64)>,
    pub line: Color,
    pub hot: bool,
}

pub(crate) fn transfer(pen: &mut Pen, t: &Transfer) {
    let at = span(t.plot);
    plain_ground(pen, t.plot);
    for &level in t.levels {
        level_line(pen, at, row_middle(t.plot, level), true, theme::grid_minor());
    }
    if !t.levels.is_empty() {
        // Unity: what the curve leaves when nothing is done.
        pen.shape(Shape::Line { at: [at[0], at[3], at[2], at[1]], width: 1.0, ink: Ink::solid(lighten(theme::bg_val(), 26)) });
    }
    let accent = theme::glow().accent;
    if let Some(x) = t.threshold {
        let colour = if t.hot { blend(theme::bg_val(), accent, 75) } else { lighten(theme::bg_val(), 16) };
        upright(pen, at, x_of(at, x), 1.0, colour);
    }
    pen.curve(at, 2.0, Ink::solid(t.line), Some(body(t.line, 60)), t.curve);
    if let Some(x) = t.threshold {
        let h = (t.curve)(x).unwrap_or(0.0);
        handle(pen, x_of(at, x), y_of(at, h), if t.hot { accent } else { t.line }, t.hot);
    }
    if let Some((x, y)) = t.live {
        light(pen, x_of(at, x), y_of(at, y), theme::playhead_fg());
    }
}

/// The gain taken off over the last few seconds, `depths` 0..1 of the
/// window's depth, oldest first, the newest at the right edge: a body
/// hanging from the top, its edge a line in the colour of the deepest.
pub(crate) fn gain_reduction(pen: &mut Pen, area: Rect, depths: &[f32], columns: usize) {
    let at = span(area);
    plain_ground(pen, area);
    // Nothing taken off: the line the body hangs from — a limiter's ceiling.
    pen.shape(Shape::Line { at: [at[0], at[1] + 0.06, at[2], at[1] + 0.06], width: 1.0, ink: Ink::solid(theme::grid_minor()) });
    if depths.is_empty() || columns == 0 {
        return;
    }
    let g = theme::glow();
    // The history's columns where the braille put them: the newest at the
    // right edge, a column a dot.
    let from = columns.saturating_sub(depths.len()) as f32 / columns as f32;
    let width = (depths.len().min(columns)) as f32 / columns as f32;
    let room = [at[0] + from * (at[2] - at[0]), at[1], at[0] + (from + width) * (at[2] - at[0]), at[3]];
    let deepest = depths.iter().copied().fold(0.0f32, f32::max);
    let edge = blend(g.meter_mid, g.meter_hot, (deepest * 100.0) as u16);
    pen.wave(room, Ink::faded(edge, 110), depths.iter().map(|&d| (0.0, d)));
    let points = pen.points(depths.iter().copied());
    pen.shape(Shape::Curve { at: room, points, width: 1.5, ink: Ink::solid(edge) });
}

/// A delay's repeats: `bars` each (across 0..1, reach 0..1), up from the
/// bottom — or alternately up and down from the middle when they ping-pong
/// — and the dry hit at the start.
pub(crate) fn taps(pen: &mut Pen, area: Rect, bars: &[(f64, f64)], ping_pong: bool, ink: Color) {
    let at = span(area);
    plain_ground(pen, area);
    upright(pen, at, at[0] + 0.25, 1.0, lighten(theme::bg_val(), 30));
    let mid = (at[1] + at[3]) / 2.0;
    if ping_pong {
        level_line(pen, at, mid, true, theme::grid_minor());
    }
    for (n, &(x, reach)) in bars.iter().enumerate() {
        let x = x_of(at, x);
        let (from, to) = if !ping_pong {
            (at[3] - 0.1, at[3] - 0.1 - reach as f32 * (at[3] - at[1] - 0.3))
        } else if n % 2 == 0 {
            (mid, mid - reach as f32 * (mid - at[1] - 0.25))
        } else {
            (mid, mid + reach as f32 * (at[3] - mid - 0.25))
        };
        pen.shape(Shape::Line { at: [x, from, x, to], width: 3.0, ink: Ink::solid(ink) });
        pen.shape(Shape::Dot { x, y: to, size: 5.0, ink: Ink::solid(lighten(ink, 25)) });
    }
}

/// A tape's loop: its points (input across, output up, both 0..1) joined
/// smoothly, with the unity line behind.
pub(crate) fn tape_loop(pen: &mut Pen, area: Rect, points: &[(f32, f32)], ink: Color) {
    let at = span(area);
    plain_ground(pen, area);
    pen.shape(Shape::Line { at: [at[0], at[3], at[2], at[1]], width: 1.0, ink: Ink::solid(theme::grid_minor()) });
    for pair in points.windows(2) {
        let [(ax, ay), (bx, by)] = [pair[0], pair[1]].map(|(x, y)| (x_of(at, f64::from(x)), y_of(at, f64::from(y))));
        pen.shape(Shape::Line { at: [ax, ay, bx, by], width: 2.0, ink: Ink::solid(ink) });
    }
}

/// A reverb's decay sketch: the highs' faster fall faint behind, the level
/// over its body, and the early reflections as ticks along the floor.
pub(crate) struct Decay<'a> {
    pub plot: Rect,
    pub level: &'a dyn Fn(f64) -> Option<f64>,
    pub highs: &'a dyn Fn(f64) -> Option<f64>,
    /// The reflections' places across, 0..1.
    pub early: &'a [f64],
    pub ink: Color,
}

pub(crate) fn decay(pen: &mut Pen, d: &Decay) {
    let at = span(d.plot);
    plain_ground(pen, d.plot);
    pen.curve(at, 1.5, Ink::solid(blend(theme::bg_val(), d.ink, 55)), None, d.highs);
    pen.curve(at, 2.0, Ink::solid(d.ink), Some(body(d.ink, 70)), d.level);
    for &x in d.early {
        let x = x_of(at, x);
        pen.shape(Shape::Line { at: [x, at[3] - 0.1, x, at[3] - 0.55], width: 2.0, ink: Ink::solid(d.ink) });
    }
}
