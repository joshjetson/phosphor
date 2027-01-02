//! The pictures beside the knobs in full resolution, for a window: each
//! curve a smooth line over a shaded body, its breakpoints handles, the
//! stage or the corner being turned lit, and what is sounding a light on
//! the line. Every place and every height comes from the same layout and
//! the same function the braille was drawn from, handed over by the
//! picture that drew it; only the look is new. In a terminal none of this
//! runs (see `pixels`).

use phosphor_app::device::env_picture::{EnvLayout, Stage};
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::pixels::{Ink, Pen, Shape, Span4};
use crate::theme::{self, blend};

/// A rectangle of cells as a shape's corners.
#[must_use]
pub(crate) fn span(r: Rect) -> Span4 {
    [f32::from(r.x), f32::from(r.y), f32::from(r.right()), f32::from(r.bottom())]
}

/// The screen's own ground under every cell of `area` the picture takes:
/// the braille's tinted cells under a curve go, for the smooth shading.
pub(crate) fn plain_ground(pen: &mut Pen, area: Rect) {
    let bg = theme::bg_val();
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            pen.ground(x, y, bg);
        }
    }
}

/// The shading under a curve in `colour`: strong at the top of the box,
/// nearly nothing at its floor.
#[must_use]
pub(crate) fn body(colour: Color, strength: u8) -> (Ink, Ink) {
    (Ink::faded(colour, strength), Ink::faded(colour, strength / 10))
}

/// The height `h` (0..1 up) inside `at`, in cells from the top.
#[must_use]
pub(crate) fn y_of(at: Span4, h: f64) -> f32 {
    at[1] + (1.0 - h.clamp(0.0, 1.0) as f32) * (at[3] - at[1])
}

/// `x` (0..1 across) inside `at`, in cells from the left.
#[must_use]
pub(crate) fn x_of(at: Span4, x: f64) -> f32 {
    at[0] + x.clamp(0.0, 1.0) as f32 * (at[2] - at[0])
}

/// A breakpoint's handle: a dot ringed in the ground, so it stands off the
/// line it sits on; a larger one for the handle being turned.
pub(crate) fn handle(pen: &mut Pen, x: f32, y: f32, colour: Color, big: bool) {
    let size = if big { 7.0 } else { 5.0 };
    pen.shape(Shape::Dot { x, y, size: size + 3.0, ink: Ink::solid(theme::bg_val()) });
    pen.shape(Shape::Dot { x, y, size, ink: Ink::solid(colour) });
}

/// Something sounding, or moving, on a line: a soft light round a bright
/// dot.
pub(crate) fn light(pen: &mut Pen, x: f32, y: f32, colour: Color) {
    pen.shape(Shape::Glow { at: [x, y, x, y], soft: 10.0, ink: Ink::faded(colour, 150) });
    pen.shape(Shape::Dot { x, y, size: 6.0, ink: Ink::solid(colour) });
}

/// A gridline straight across `at` at row `y` (in cells), on whole pixels.
pub(crate) fn level_line(pen: &mut Pen, at: Span4, y: f32, dashed: bool, colour: Color) {
    let ink = Ink::solid(colour);
    if !dashed {
        pen.shape(Shape::Line { at: [at[0], y, at[2], y], width: 1.0, ink });
        return;
    }
    // Dashes half a cell long, as the terminal's `┈` reads.
    let mut x = at[0];
    while x < at[2] {
        pen.shape(Shape::Line { at: [x, y, (x + 0.5).min(at[2]), y], width: 1.0, ink });
        x += 1.0;
    }
}

/// A line straight down `at` at `x`.
pub(crate) fn upright(pen: &mut Pen, at: Span4, x: f32, width: f32, colour: Color) {
    pen.shape(Shape::Line { at: [x, at[1], x, at[3]], width, ink: Ink::solid(colour) });
}

/// A panel's title row: a soft band of its colour fading down behind the
/// words, and its rule a fine line either side of them — the words end at
/// column `words_end`.
pub(crate) fn header(pen: &mut Pen, row: Rect, words_end: u16, colour: Color) {
    let at = span(row);
    pen.shape(Shape::Shade { at, round: 3.0, top: Ink::faded(colour, 34), bottom: Ink::faded(colour, 0) });
    let y = at[1] + 0.5;
    let ink = Ink::solid(colour);
    pen.shape(Shape::Line { at: [at[0], y, at[0] + 0.7, y], width: 1.0, ink });
    let from = f32::from(words_end) + 0.3;
    if from < at[2] {
        pen.shape(Shape::Line { at: [from, y, at[2], y], width: 1.0, ink: Ink::faded(colour, 150) });
    }
}

/// The symbols a box's frame is drawn with, which a panel takes over.
pub(crate) const FRAME_MARKS: &[char] = &['\u{2500}', '\u{2502}', '\u{250C}', '\u{2510}', '\u{2514}', '\u{2518}'];

/// A boxed section as a panel: faintly filled in its colour, lit from
/// above, its frame a fine rounded line through the middle of the frame's
/// cells, opened where the title (columns `title`) sits on it.
pub(crate) fn panel(pen: &mut Pen, rect: Rect, title: (u16, u16), colour: Color) {
    let at = [f32::from(rect.x) + 0.5, f32::from(rect.y) + 0.5, f32::from(rect.right()) - 0.5, f32::from(rect.bottom()) - 0.5];
    pen.shape(Shape::Shade { at, round: 6.0, top: Ink::faded(colour, 30), bottom: Ink::faded(colour, 8) });
    pen.shape(Shape::Box { at, inset: 0.0, round: 6.0, hollow: 1.0, ink: Ink::faded(colour, 150) });
    if title.1 > title.0 {
        let y = f32::from(rect.y);
        let gap = [f32::from(title.0) - 0.2, y + 0.2, f32::from(title.1) + 0.2, y + 0.8];
        pen.shape(Shape::Box { at: gap, inset: 0.0, round: 0.0, hollow: 0.0, ink: Ink::solid(theme::bg_val()) });
    }
}

/// The middle of the row a level line stands in — as the cells put the
/// line and its label, level `h` (0..1 up) rounded to a row of `plot`.
#[must_use]
pub(crate) fn row_middle(plot: Rect, h: f64) -> f32 {
    let rows = f32::from(plot.height.saturating_sub(1));
    f32::from(plot.y) + ((1.0 - h as f32) * rows).round() + 0.5
}

/// An envelope: its body shaded, its line, a handle at the top of the
/// attack, at each end of the sustain and at the end, the stage the cursor
/// is on lit in the accent, the sustain's level dashed across, and a note
/// sounding lit where it is on the line, its stage glowing.
pub(crate) fn envelope(pen: &mut Pen, plot: Rect, layout: &EnvLayout, ink: Color, hot: Option<Stage>, live: Option<f64>) {
    let at = span(plot);
    plain_ground(pen, plot);
    let height = |x: f64| Some(layout.height(x));
    let sustain_y = y_of(at, layout.shape.sustain.clamp(0.0, 1.0) * phosphor_app::device::env_picture::PEAK);
    level_line(pen, at, sustain_y, true, blend(theme::bg_val(), ink, 35));
    pen.curve(at, 2.0, Ink::solid(ink), Some(body(ink, 80)), &height);
    let accent = theme::glow().accent;
    let sounding = live.map(|x| layout.stage_at(x));
    for (stage, colour, strength) in [(sounding, theme::lane_glow(), 120), (hot, accent, 110)] {
        let Some(stage) = stage else { continue };
        let (a, b) = (layout.bounds[stage as usize], layout.bounds[stage as usize + 1]);
        if b <= a {
            continue;
        }
        let part = [x_of(at, a), at[1], x_of(at, b), at[3]];
        pen.curve(part, 3.0, Ink::solid(colour), Some(body(colour, strength)), &|u| height(a + u * (b - a)));
    }
    for (i, x) in layout.bounds.iter().enumerate().skip(1) {
        let lit = hot.is_some_and(|s| s as usize + 1 == i);
        handle(pen, x_of(at, *x), y_of(at, layout.height(*x)), if lit { accent } else { ink }, lit);
    }
    if let Some(x) = live {
        light(pen, x_of(at, x), y_of(at, layout.height(x)), theme::playhead_fg());
    }
}

/// A filter's response: faint lines at the levels the cells label and at
/// 100 Hz, 1 kHz and 10 kHz, the corner's line, the body under the curve
/// and the line, and a handle on the line at the corner.
pub(crate) struct FilterPicture<'a> {
    /// The plot's cells, and the rows the level lines stand in (the middle
    /// of each, as the labels sit), as heights 0..1 up.
    pub plot: Rect,
    pub levels: &'a [f64],
    /// Where the decades and the corner are across, 0..1.
    pub decades: &'a [f64],
    pub corner: Option<f64>,
    pub line: Color,
    pub hot: bool,
    pub curve: &'a dyn Fn(f64) -> Option<f64>,
    /// The signal through the filter, behind everything, while it plays.
    pub behind: Option<super::signal::Behind<'a>>,
}

pub(crate) fn filter(pen: &mut Pen, f: &FilterPicture) {
    let at = span(f.plot);
    plain_ground(pen, f.plot);
    if let Some(behind) = f.behind {
        super::signal::picture(pen, at, behind);
    }
    for &level in f.levels {
        level_line(pen, at, row_middle(f.plot, level), true, theme::grid_minor());
    }
    for &t in f.decades {
        upright(pen, at, x_of(at, t), 1.0, blend(theme::bg_val(), theme::grid_minor(), 60));
    }
    let accent = theme::glow().accent;
    if let Some(t) = f.corner {
        let colour = if f.hot { blend(theme::bg_val(), accent, 70) } else { theme::lighten(theme::bg_val(), 18) };
        upright(pen, at, x_of(at, t), 1.0, colour);
    }
    pen.curve(at, 2.0, Ink::solid(f.line), Some(body(f.line, 70)), f.curve);
    if let Some(t) = f.corner {
        let h = (f.curve)(t).unwrap_or(0.0);
        handle(pen, x_of(at, t), y_of(at, h), if f.hot { accent } else { f.line }, f.hot);
    }
}

/// An oscillator's wave about its middle line: the line, the wave's body
/// shaded out from it, the wave, and where a synced wave's master restarts
/// it, each a faint line down.
pub(crate) fn oscillator(pen: &mut Pen, area: Rect, ruled: bool, height: &dyn Fn(f64) -> Option<f64>, ink: Color, restarts: &[f64]) {
    let at = span(area);
    plain_ground(pen, area);
    if ruled {
        let mid = f32::from(area.y + area.height / 2) + 0.5;
        level_line(pen, at, mid, true, theme::grid_minor());
    }
    for &t in restarts {
        upright(pen, at, x_of(at, t), 1.0, blend(theme::bg_val(), ink, 45));
    }
    let points = pen.sample(at, height);
    let (top, bottom) = body(ink, 55);
    pen.shape(Shape::Fill { at, points, base: 0.5, top, bottom });
    pen.shape(Shape::Curve { at, points, width: 2.0, ink: Ink::solid(ink) });
}

/// A wave about a middle line: the line, and where it is now lit.
pub(crate) fn wave(pen: &mut Pen, area: Rect, ruled: bool, height: &dyn Fn(f64) -> Option<f64>, ink: Color, now: Option<f64>) {
    let at = span(area);
    plain_ground(pen, area);
    if ruled {
        let mid = f32::from(area.y + area.height / 2) + 0.5;
        level_line(pen, at, mid, true, theme::grid_minor());
    }
    pen.curve(at, 2.0, Ink::solid(ink), None, height);
    if let Some(t) = now {
        light(pen, x_of(at, t), y_of(at, height(t).unwrap_or(0.5)), theme::playhead_fg());
    }
}
