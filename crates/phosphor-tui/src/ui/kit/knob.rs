//! A knob ring: a 270° arc of braille dots, lit up to the value, with the
//! value written in the gap at the bottom — the Device Face pages' control.
//!
//! A bipolar knob (pan, a filter's envelope amount) lights from the top
//! centre outward, so zero reads as nothing lit. The large size draws its lit
//! arc two dots thick, which is what makes it read from across a room.
//!
//! A modulated knob carries a second arc inside the first, in its source's
//! colour, over the travel its routings can move it, and a bright dot on
//! the ring where the newest note has it now — every device's knob, the
//! one drawing.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use super::plot::Dots;
use crate::pixels::{Ink, Pen, Shape, Takes};
use crate::theme;

/// The two sizes: 6 cells by 3 rows, and 8 by 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KnobSize {
    Small,
    Large,
}

impl KnobSize {
    /// Cells across and rows down.
    #[must_use]
    pub fn cells(self) -> (u16, u16) {
        match self {
            Self::Small => (6, 3),
            Self::Large => (8, 4),
        }
    }
}

/// One knob to draw.
pub(crate) struct Ring<'a> {
    /// Where it points, 0..1 across its travel.
    pub value: f32,
    pub bipolar: bool,
    /// The lit arc's colour: [`crate::theme::Glow::knob_lit`] on the
    /// selected knob, the track's colour on the others.
    pub lit: Color,
    /// What is written in the gap.
    pub text: &'a str,
    pub size: KnobSize,
    /// What modulation moves it over, where anything does.
    pub swing: Option<Swing>,
}

/// A modulation's reach over a knob: the travel from `low` to `high`
/// (0..1) in `colour`, and where the newest note has it now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Swing {
    pub low: f32,
    pub high: f32,
    pub live: Option<f32>,
    pub colour: Color,
}

/// The arc starts at the lower left and sweeps clockwise to the lower right.
const START_DEG: f32 = 225.0;
const SWEEP_DEG: f32 = 270.0;

/// Draw a knob with its top left at `(x, y)`. Ink only, like the plot.
pub(crate) fn knob(buf: &mut Buffer, x: u16, y: u16, ring: &Ring) {
    let (w, h) = ring.size.cells();
    let mut dots = Dots::new(usize::from(w), usize::from(h));
    let centre = ((f32::from(w) * 2.0 - 1.0) / 2.0, (f32::from(h) * 4.0 - 1.0) / 2.0);
    let radius = centre.0 + 0.1;
    let thick = ring.size == KnobSize::Large;
    let v = ring.value.clamp(0.0, 1.0);
    let lit = Style::default().fg(ring.lit);
    let unlit = Style::default().fg(theme::glow().knob_unlit);
    let (lo, hi) = lit_span(v, ring.bipolar);
    // Enough steps that every dot on the largest ring is visited.
    const STEPS: usize = 96;
    for i in 0..=STEPS {
        let f = i as f32 / STEPS as f32;
        let on = f >= lo && f <= hi;
        let a = angle(f);
        let radii: &[f32] = if on && thick { &[radius, radius - 1.2] } else { &[radius] };
        for r in radii {
            let (px, py) = (centre.0 + r * a.cos(), centre.1 - r * a.sin());
            dots.set(px.round() as i32, py.round() as i32, if on { lit } else { unlit }, u8::from(on) + 1);
        }
    }
    // The modulation's reach, an arc inside the ring, and the live dot on it.
    if let Some(swing) = ring.swing {
        let inner = radius - if thick { 2.4 } else { 1.4 };
        let reach = Style::default().fg(swing.colour);
        for i in 0..=STEPS {
            let f = i as f32 / STEPS as f32;
            if f >= swing.low && f <= swing.high {
                let a = angle(f);
                dots.set((centre.0 + inner * a.cos()).round() as i32, (centre.1 - inner * a.sin()).round() as i32, reach, 3);
            }
        }
        if let Some(live) = swing.live {
            let a = angle(live.clamp(0.0, 1.0));
            let glow = Style::default().fg(theme::glow().accent);
            dots.set((centre.0 + radius * a.cos()).round() as i32, (centre.1 - radius * a.sin()).round() as i32, glow, 4);
        }
    }
    // The pointer: a short spoke from the middle toward the value.
    let a = angle(v);
    let spoke = if thick { 1..=4 } else { 2..=3 };
    for k in spoke {
        let (px, py) = (centre.0 + k as f32 * a.cos(), centre.1 - k as f32 * a.sin());
        dots.set(px.round() as i32, py.round() as i32, lit, 3);
    }
    dots.blit(buf, x, y);
    let text_w = ring.text.chars().count() as u16;
    let tx = x + (w / 2).saturating_sub(text_w / 2);
    for (i, ch) in ring.text.chars().enumerate() {
        let at = (tx + i as u16, y + h - 1);
        if at.0 < x + w && buf.area.contains(at.into()) {
            let c = &mut buf[at];
            c.set_char(ch).set_fg(ring.lit);
            c.modifier.insert(Modifier::BOLD);
        }
    }
    crate::pixels::add(buf, ratatui::layout::Rect::new(x, y, w, h), Takes::Braille, |pen| picture(pen, x, y, ring));
}

/// The travel a knob at `v` lights, as fractions of it: from the start up
/// to the value, or for a bipolar knob from the top centre out to it.
fn lit_span(v: f32, bipolar: bool) -> (f32, f32) {
    if bipolar { (v.min(0.5), v.max(0.5)) } else { (0.0, v) }
}

/// Where `f` of the travel is on the ring, as an angle.
fn angle(f: f32) -> f32 {
    START_DEG.to_radians() - f * SWEEP_DEG.to_radians()
}

/// The knob in full resolution, for a window: the ring's track, the lit
/// arc over it, the pointer, and the modulation's reach and live dot
/// inside — the same arithmetic as the dots above.
fn picture(pen: &mut Pen, x: u16, y: u16, ring: &Ring) {
    let (w, h) = ring.size.cells();
    let at = [f32::from(x), f32::from(y), f32::from(x + w), f32::from(y + h)];
    let thick = if ring.size == KnobSize::Large { 4.0 } else { 3.0 };
    let arc = |from: f32, to: f32, inset: f32, width: f32, colour: Color| Shape::Arc {
        at,
        from: angle(from),
        to: angle(to),
        inset,
        width,
        ink: Ink::solid(colour),
    };
    let unlit = theme::glow().knob_unlit;
    // A face inside the ring, lit a little from above: the knob reads as a
    // thing to turn, flat enough to suit every theme.
    let bg = theme::bg_val();
    let (top, bottom) = (Ink::solid(theme::blend(bg, unlit, 40)), Ink::solid(theme::blend(bg, unlit, 12)));
    pen.shape(Shape::Disc { at, inset: thick + 3.0, top, bottom });
    pen.shape(arc(0.0, 1.0, 1.0, thick - 1.0, unlit));
    let v = ring.value.clamp(0.0, 1.0);
    let (lo, hi) = lit_span(v, ring.bipolar);
    pen.shape(arc(lo, hi, 0.5, thick, ring.lit));
    if let Some(swing) = ring.swing {
        let (low, high) = (swing.low.max(0.0), swing.high.min(1.0));
        if low <= high {
            pen.shape(arc(low, high, thick + 2.0, 2.0, swing.colour));
        }
        if let Some(live) = swing.live {
            let live = live.clamp(0.0, 1.0);
            pen.shape(arc(live, live, 0.0, thick + 2.0, theme::glow().accent));
        }
    }
    pen.shape(Shape::Spoke { at, angle: angle(v), from: 0.2, to: 0.62, width: 2.5, ink: Ink::solid(ring.lit) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn lit_cells(value: f32, bipolar: bool) -> usize {
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 3));
        let lit = Color::Rgb(250, 1, 1);
        knob(&mut buf, 0, 0, &Ring { value, bipolar, lit, text: "", size: KnobSize::Small, swing: None });
        buf.content.iter().filter(|c| c.fg == lit).count()
    }

    /// A modulation's reach is drawn in its colour, more of it for a wider
    /// reach; with none, nothing is.
    #[test]
    fn the_reach_is_drawn_in_its_colour() {
        let colour = Color::Rgb(1, 250, 1);
        let drawn = |low: f32, high: f32| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 8, 4));
            let swing = Swing { low, high, live: None, colour };
            let ring = Ring { value: 0.5, bipolar: false, lit: Color::Rgb(9, 9, 9), text: "", size: KnobSize::Large, swing: Some(swing) };
            knob(&mut buf, 0, 0, &ring);
            buf.content.iter().filter(|c| c.fg == colour).count()
        };
        assert!(drawn(0.4, 0.6) > 0, "no reach drawn");
        assert!(drawn(0.1, 0.9) > drawn(0.4, 0.6));
        assert_eq!(drawn(2.0, 3.0), 0, "a reach past the travel was drawn");
    }

    /// More value, more ring; a bipolar knob at the middle lights only its
    /// pointer, and at either end lights half the ring.
    #[test]
    fn the_arc_follows_the_value() {
        assert!(lit_cells(0.0, false) < lit_cells(0.5, false));
        assert!(lit_cells(0.5, false) < lit_cells(1.0, false));
        assert!(lit_cells(0.5, true) < lit_cells(0.0, true));
        assert!(lit_cells(0.5, true) < lit_cells(1.0, true));
    }

    /// The value sits inside the knob's own cells, even a long one, and a
    /// knob at the screen's edge is clipped rather than a panic.
    #[test]
    fn the_text_stays_in_the_gap() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 4));
        let ring = Ring { value: 0.3, bipolar: false, lit: Color::Rgb(9, 9, 9), text: "12.5k", size: KnobSize::Small, swing: None };
        knob(&mut buf, 0, 0, &ring);
        let bottom: String = (0..10).map(|x| buf[(x, 2)].symbol().to_string()).collect();
        assert!(bottom.contains("12.5k"), "{bottom}");
        knob(&mut buf, 6, 2, &Ring { value: 1.0, text: "x", size: KnobSize::Large, ..ring });
    }
}
