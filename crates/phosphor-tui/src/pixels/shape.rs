//! What a widget's picture is made of: shapes laid on the cell grid, in
//! the grid's own coordinates, and the cells each picture takes over.
//!
//! A cell is one unit across and one down, whatever its size in pixels,
//! so the places here are the very numbers the terminal's drawing worked
//! out. Only thicknesses are in another unit, the hair: an eighth of a
//! cell's width — a device pixel at the text's usual size on a plain
//! screen, two on a Retina one — so a line keeps its weight against the
//! text at any size.

use ratatui::layout::Rect;
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

/// A colour at an opacity, 255 being solid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ink {
    #[serde(with = "colour")]
    pub colour: Color,
    pub alpha: u8,
}

impl Ink {
    #[must_use]
    pub fn solid(colour: Color) -> Self {
        Self { colour, alpha: 255 }
    }

    #[must_use]
    pub fn faded(colour: Color, alpha: u8) -> Self {
        Self { colour, alpha }
    }
}

/// Corners in cells: `[x0, y0, x1, y1]`, the left and top first.
pub type Span4 = [f32; 4];

/// A curve's point that is not there: the line lifts and starts again
/// after it. A number rather than NaN, so a saved frame keeps it.
pub const GAP: f32 = -1.0e6;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    /// A box, drawn `inset` hairs in from every side, its corners rounded
    /// by `round` hairs; an outline `hollow` hairs thick when that is more
    /// than nothing.
    Box { at: Span4, inset: f32, round: f32, hollow: f32, ink: Ink },
    /// A line between two points, `width` hairs across. One straight
    /// across or down is laid on whole pixels, as a grid line must be.
    Line { at: Span4, width: f32, ink: Ink },
    /// Part of the largest circle the box `at` holds, `inset` hairs in
    /// from its edge and `width` across, with round ends: clockwise from
    /// the angle `from` to the angle `to` (radians, anticlockwise from
    /// three o'clock, as the knob's own arithmetic has them). The same
    /// angle twice is a dot.
    Arc { at: Span4, from: f32, to: f32, inset: f32, width: f32, ink: Ink },
    /// A spoke of that circle at `angle`, from `from` to `to` of its radius.
    Spoke { at: Span4, angle: f32, from: f32, to: f32, width: f32, ink: Ink },
    /// A round dot `size` hairs across, its middle at `(x, y)` in cells.
    Dot { x: f32, y: f32, size: f32, ink: Ink },
    /// A waveform across the box: `columns` indexes pairs of
    /// [`Overlays::values`], each a column's top and bottom as fractions of
    /// the box's height from its top, the columns spread evenly across it.
    Wave { at: Span4, columns: [u32; 2], ink: Ink },
    /// A smooth line through `points`, which index [`Overlays::values`]:
    /// each a height as a fraction of the box from its top, the points
    /// spread evenly across it; a [`GAP`] lifts the pen. `width` hairs
    /// across.
    Curve { at: Span4, points: [u32; 2], width: f32, ink: Ink },
    /// The ground between such a line and the level `base` (a fraction of
    /// the box from its top: 1 its bottom, the body of an envelope or a
    /// filter; the 0 dB line, an EQ's), shaded from `top` at the box's edge
    /// farthest from the base to `bottom` at the base.
    Fill { at: Span4, points: [u32; 2], base: f32, top: Ink, bottom: Ink },
    /// A soft light round the box `at` (which may be no wider than a line,
    /// or a point), fading to nothing `soft` hairs out from it.
    Glow { at: Span4, soft: f32, ink: Ink },
    /// A box shaded from `top` at its top edge to `bottom` at its bottom
    /// edge, its corners rounded by `round` hairs: a panel, a knob's face.
    Shade { at: Span4, round: f32, top: Ink, bottom: Ink },
    /// A box shaded from `left` at its left edge to `right` at its right:
    /// the light trailing the playhead across a clip.
    Sweep { at: Span4, left: Ink, right: Ink },
    /// The largest circle the box `at` holds, `inset` hairs in from its
    /// edge, shaded from `top` to `bottom`: a knob's face.
    Disc { at: Span4, inset: f32, top: Ink, bottom: Ink },
    /// A flat-topped, flat-bottomed shape with slanting sides — a lane of
    /// a road seen in perspective, or a note or a beam on it: its top edge
    /// across from `top[0]` to `top[1]` at height `y[0]`, its bottom edge
    /// from `bottom[0]` to `bottom[1]` at `y[1]`, in cells; shaded from
    /// `shade[0]` at the top to `shade[1]` at the bottom — or, `round`,
    /// from `shade[0]` down its middle to `shade[1]` at its sides, softly,
    /// as light lies on a rod.
    Slant { y: [f32; 2], top: [f32; 2], bottom: [f32; 2], shade: [Ink; 2], round: bool },
}

/// A rectangle of cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl From<Rect> for Area {
    fn from(r: Rect) -> Self {
        Self { x: r.x, y: r.y, w: r.width, h: r.height }
    }
}

/// One cell of a picture's area: whether the picture takes it over, and
/// the ground it is painted on there.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Owned {
    /// The cell as the widget left it ([`super::print`]). A cell something
    /// else drew over later no longer matches, and is drawn as a cell, over
    /// the picture: a menu, a flash, a hint.
    pub print: u64,
    /// Whether the picture draws this cell's symbol, or leaves it to be
    /// drawn over the picture — a word, a mark of its own.
    pub takes: bool,
    /// The ground under the picture here, where it is not the cell's own:
    /// a note's cells are the note's colour in the terminal, and the row's
    /// under its picture.
    #[serde(with = "ground")]
    pub ground: Option<Color>,
}

/// One widget's picture: its area, its cells and its shapes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub area: Area,
    /// Its cells in [`Overlays::cells`], row by row across the area.
    pub cells: [u32; 2],
    /// Its shapes in [`Overlays::shapes`], drawn in this order.
    pub shapes: [u32; 2],
    /// Drawn under every picture that is not: a panel made once what is
    /// in it has been drawn, so its cells are as they stay.
    #[serde(default)]
    pub under: bool,
}

/// Something drawn over the screen — a menu, a card, a question — and how
/// many pictures were made before it: those are kept out of its area,
/// whatever its cells happen to look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cover {
    pub area: Area,
    pub after: u32,
}

/// What the player is working on, for the window's glow to light more
/// brightly: the cells the terminal marks as the cursor, the focus or the
/// control held — `strength` times the glow everything else has.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lit {
    pub area: Area,
    pub strength: f32,
}

/// The screen's ground, as the window's glow needs it: light themes are
/// glowed as ink soaking into paper rather than light on a dark screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    #[serde(with = "colour")]
    pub colour: Color,
    pub light: bool,
}

/// A frame's pictures, each in the order drawn, and what covers them.
/// Kept in lists rather than one per picture, so a frame reuses the room
/// the last one made.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Overlays {
    pub overlays: Vec<Overlay>,
    pub cells: Vec<Owned>,
    pub shapes: Vec<Shape>,
    pub values: Vec<f32>,
    #[serde(default)]
    pub covers: Vec<Cover>,
    /// What the player is working on, glowing brighter.
    #[serde(default)]
    pub lit: Vec<Lit>,
    /// The theme's ground the frame was drawn on.
    #[serde(default)]
    pub ground: Option<Ground>,
}

impl Overlays {
    #[must_use]
    pub const fn new() -> Self {
        Self { overlays: Vec::new(), cells: Vec::new(), shapes: Vec::new(), values: Vec::new(), covers: Vec::new(), lit: Vec::new(), ground: None }
    }

    pub fn clear(&mut self) {
        self.overlays.clear();
        self.cells.clear();
        self.shapes.clear();
        self.values.clear();
        self.covers.clear();
        self.lit.clear();
        self.ground = None;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.overlays.is_empty()
    }

    /// `overlay`'s cells, row by row.
    #[must_use]
    pub fn cells_of(&self, overlay: &Overlay) -> &[Owned] {
        &self.cells[overlay.cells[0] as usize..overlay.cells[1] as usize]
    }

    #[must_use]
    pub fn shapes_of(&self, overlay: &Overlay) -> &[Shape] {
        &self.shapes[overlay.shapes[0] as usize..overlay.shapes[1] as usize]
    }

    /// A waveform's columns, as (top, bottom) pairs.
    pub fn columns(&self, range: [u32; 2]) -> impl Iterator<Item = (f32, f32)> + '_ {
        let v = &self.values;
        (range[0] as usize..range[1] as usize).step_by(2).map(move |i| (v[i], v[i + 1]))
    }

    /// A curve's heights, in order.
    #[must_use]
    pub fn points(&self, range: [u32; 2]) -> &[f32] {
        &self.values[range[0] as usize..range[1] as usize]
    }
}

/// A colour in a saved frame, as ratatui writes one: `#rrggbb`, a name, or
/// a number.
mod colour {
    use ratatui::style::Color;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(c: &Color, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&c.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

mod ground {
    use ratatui::style::Color;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(c: &Option<Color>, s: S) -> Result<S::Ok, S::Error> {
        match c {
            Some(c) => s.serialize_some(&c.to_string()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Color>, D::Error> {
        let text = Option::<String>::deserialize(d)?;
        text.map(|t| t.parse().map_err(serde::de::Error::custom)).transpose()
    }
}
