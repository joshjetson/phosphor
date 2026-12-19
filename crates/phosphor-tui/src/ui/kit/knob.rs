//! A knob ring: a 270° arc of braille dots, lit up to the value, with the
//! value written in the gap at the bottom — the Device Face pages' control.
//!
//! A bipolar knob (pan, a filter's envelope amount) lights from the top
//! centre outward, so zero reads as nothing lit. The large size draws its lit
//! arc two dots thick, which is what makes it read from across a room.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use super::plot::Dots;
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
    let (start, sweep) = (START_DEG.to_radians(), SWEEP_DEG.to_radians());
    // Enough steps that every dot on the largest ring is visited.
    const STEPS: usize = 96;
    for i in 0..=STEPS {
        let f = i as f32 / STEPS as f32;
        let on = if ring.bipolar { f >= v.min(0.5) && f <= v.max(0.5) } else { f <= v };
        let a = start - f * sweep;
        let radii: &[f32] = if on && thick { &[radius, radius - 1.2] } else { &[radius] };
        for r in radii {
            let (px, py) = (centre.0 + r * a.cos(), centre.1 - r * a.sin());
            dots.set(px.round() as i32, py.round() as i32, if on { lit } else { unlit }, u8::from(on) + 1);
        }
    }
    // The pointer: a short spoke from the middle toward the value.
    let a = start - v * sweep;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn lit_cells(value: f32, bipolar: bool) -> usize {
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 3));
        let lit = Color::Rgb(250, 1, 1);
        knob(&mut buf, 0, 0, &Ring { value, bipolar, lit, text: "", size: KnobSize::Small });
        buf.content.iter().filter(|c| c.fg == lit).count()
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
        knob(&mut buf, 0, 0, &Ring { value: 0.3, bipolar: false, lit: Color::Rgb(9, 9, 9), text: "12.5k", size: KnobSize::Small });
        let bottom: String = (0..10).map(|x| buf[(x, 2)].symbol().to_string()).collect();
        assert!(bottom.contains("12.5k"), "{bottom}");
        knob(&mut buf, 6, 2, &Ring { value: 1.0, bipolar: false, lit: Color::Rgb(9, 9, 9), text: "x", size: KnobSize::Large });
    }
}
