//! The piano roll in full resolution, for a window: notes as rounded bars
//! from where they really start to where they really stop, in the colour
//! their velocity gave them, selected ones ringed; the grid's lines on
//! whole pixels, heavier at the bars; the highlight boxed; the playhead a
//! thin line that moves between cells.
//!
//! Gathered while [`super::piano_roll`] draws its rows — the grounds the
//! notes sit on, each note's place and style — so everything here is what
//! the cells were drawn from, never worked out again.

use super::motion::beam::{self, Beam, Lighting};
use super::*;
use crate::pixels::{self, Ink, Pen, Shape, Takes};
use ratatui::buffer::Buffer;

/// What the roll drew, a row at a time.
pub(super) struct Roll {
    w: usize,
    /// Each grid cell's ground before the notes went on, row by row.
    grounds: Vec<(usize, Vec<Color>)>,
    notes: Vec<Note>,
    ghosts: Vec<(usize, (f64, f64), Color)>,
}

struct Note {
    row: usize,
    place: (f64, f64),
    style: Style,
    /// The ring a selected note, or the edit cursor's, wears.
    ring: Option<Color>,
    /// Left to chance: drawn lighter, as its shaded cells are.
    maybe: bool,
    /// Under the playhead while motion is on: lit from within.
    sounding: bool,
}

/// The marks over the grid the roll worked out once for every row, and
/// the dots the sparks lit over it.
pub(super) struct Marks<'a> {
    pub gridlines: &'a [(usize, char, Color)],
    pub playhead: Option<f64>,
    pub highlight: Option<(usize, usize)>,
    pub sparks: &'a [super::motion::sparks::Flying],
    /// Whether motion lights the playhead: while it plays, with motion on.
    pub glow: bool,
    /// What moves the playhead's light: the travelling highlight, the beat.
    pub light: Lighting,
    /// How many milliseconds of the song a column is, for how long ago the
    /// playhead reached a note it is in.
    pub ms_per_col: f32,
}

/// How many milliseconds of the song at the playhead a column of the roll
/// is, the roll showing `share` of a clip `clip_len` ticks long across
/// `cols` columns.
pub(super) fn ms_per_column(nav: &NavState, snap: &TransportSnapshot, clip_len: i64, share: f64, cols: usize) -> f32 {
    let ticks = clip_len as f64 * share / cols.max(1) as f64;
    let ppq = phosphor_core::transport::Transport::PPQ as f64;
    (ticks / ppq * 60_000.0 / nav.tempo.bpm_at(snap.position_ticks)) as f32
}

impl Roll {
    pub fn new(w: usize) -> Self {
        Self { w, grounds: Vec::new(), notes: Vec::new(), ghosts: Vec::new() }
    }

    pub fn grounds(&mut self, row: usize, cells: &[(char, Style)]) {
        self.grounds.push((row, cells.iter().take(self.w).map(|c| c.1.bg.unwrap_or(theme::bg_val())).collect()));
    }

    pub fn ghost(&mut self, row: usize, place: (f64, f64), colour: Color) {
        self.ghosts.push((row, place, colour));
    }

    pub fn note(&mut self, row: usize, place: (f64, f64), style: Style, ring: Option<Color>, maybe: bool, sounding: bool) {
        self.notes.push(Note { row, place, style, ring, maybe, sounding });
    }
}

/// The roll's picture over its `grid` of note rows.
pub(super) fn add(buf: &Buffer, grid: Rect, roll: &Roll, marks: &Marks) {
    pixels::add(buf, grid, Takes::Ink, |pen| {
        let (left, top) = (f32::from(grid.x), f32::from(grid.y));
        let bottom = top + f32::from(grid.height);
        let right = left + roll.w as f32;
        for (row, cells) in &roll.grounds {
            for (x, &colour) in cells.iter().enumerate() {
                pen.ground(grid.x + x as u16, grid.y + *row as u16, colour);
            }
        }
        // Each line where its column starts: the terminal's stroke stands
        // in the cell before the edge, the pixels on the edge itself.
        for &(x, ch, colour) in marks.gridlines {
            let at = left + x as f32 + 1.0;
            let width = if ch == '\u{2502}' { 2.0 } else { 1.0 };
            pen.shape(Shape::Line { at: [at, top, at, bottom], width, ink: Ink::solid(colour) });
        }
        let span = |row: usize, (a, b): (f64, f64)| {
            let y = top + row as f32;
            [left + (a.max(0.0) as f32), y, (left + b as f32).min(right), y + 1.0]
        };
        for &(row, place, colour) in &roll.ghosts {
            pen.shape(Shape::Box { at: span(row, place), inset: 1.5, round: 2.5, hollow: 1.0, ink: Ink::solid(colour) });
        }
        // The playhead's light, under the notes so it never blurs an edge.
        if let Some(x) = marks.playhead.filter(|_| marks.glow) {
            let x = left + x as f32;
            let lift = 1.0 + marks.light.pulse * 2.0;
            pen.shape(Shape::Glow { at: [x, top, x, bottom], soft: 7.0, ink: Ink::faded(theme::playhead_fg(), (70.0 * lift) as u8) });
        }
        for note in &roll.notes {
            draw_note(pen, span(note.row, note.place), note);
        }
        if let Some(x) = marks.playhead.filter(|_| marks.glow) {
            for note in roll.notes.iter().filter(|n| n.sounding) {
                contact(pen, (left + x as f32, top + note.row as f32 + 0.5), (x - note.place.0) as f32 * marks.ms_per_col, &marks.light);
            }
        }
        if let Some((x0, x1)) = marks.highlight.filter(|(a, b)| b > a) {
            let at = [left + x0 as f32, top, left + x1 as f32, bottom];
            pen.shape(Shape::Box { at, inset: 0.0, round: 1.0, hollow: 1.5, ink: Ink::faded(theme::amber_val(), 200) });
        }
        for spark in marks.sparks {
            sparkle(pen, spark);
        }
        playhead(pen, left, (top, bottom), marks.playhead, marks.glow.then_some(&marks.light));
    });
    // The window's glow brighter on the notes the cursor holds and down the
    // playhead's column.
    for note in roll.notes.iter().filter(|n| n.ring.is_some()) {
        let (a, b) = note.place;
        let x = a.max(0.0).floor() as u16;
        let w = (b.ceil() as u16).saturating_sub(x).max(1);
        pixels::light(Rect::new(grid.x + x, grid.y + note.row as u16, w, 1).intersection(grid), pixels::FOCUS);
    }
    if let Some(x) = marks.playhead.filter(|x| *x >= 0.0) {
        pixels::light(Rect::new(grid.x + x as u16, grid.y, 1, grid.height).intersection(grid), pixels::MOVING);
    }
}

/// A spark: a soft round ember with a light round it, and a trail behind
/// it through where it was, thinning and fading to nothing — a comet's
/// tail, not a stick.
fn sparkle(pen: &mut Pen, s: &super::motion::sparks::Flying) {
    use super::motion::sparks::TRAIL;
    for k in (1..TRAIL).rev() {
        let ((ax, ay), (bx, by)) = (s.trail[k], s.trail[k - 1]);
        if (ax - bx).abs() + (ay - by).abs() < 0.02 {
            continue;
        }
        // Nearest the head, nearly the ember's width and strength.
        let near = 1.0 - (k - 1) as f32 / (TRAIL - 1) as f32;
        let ink = Ink::faded(s.colour, (150.0 * near * near) as u8);
        pen.shape(Shape::Line { at: [ax, ay, bx, by], width: 1.0 + 3.0 * near, ink });
    }
    let (hx, hy) = s.trail[0];
    pen.shape(Shape::Glow { at: [hx, hy, hx, hy], soft: 9.0, ink: Ink::faded(s.colour, 130) });
    pen.shape(Shape::Dot { x: hx, y: hy, size: 5.0, ink: Ink::faded(s.colour, 220) });
    pen.shape(Shape::Dot { x: hx, y: hy, size: 2.5, ink: Ink::solid(theme::lighten(s.colour, 40)) });
}

/// How wide the playhead's lit body is, in cells: three or four device
/// pixels round a one-pixel core.
const PLAYHEAD_WIDTH: f32 = 0.25;

/// The playhead as a lit rod down `top..bottom`: a body in its colour and
/// a thin core nearly white, and while motion lights it the highlight
/// travelling up it (its soft light is laid under the notes, in [`add`]).
/// Without `light`, the body and core alone.
fn playhead(pen: &mut Pen, left: f32, (top, bottom): (f32, f32), at: Option<f64>, light: Option<&Lighting>) {
    let Some(x) = at else { return };
    let x = left + x as f32;
    let rod = Beam { foot: (x, bottom), top: (x, top), width: [PLAYHEAD_WIDTH; 2], colour: theme::playhead_fg(), bright: 1.0, fades: false };
    beam::draw(pen, &rod, light.unwrap_or(&Lighting::still()));
}

/// Where the playhead crosses a note it is sounding, `since_ms` after it
/// reached the note's start: a small steady pool of light, and a brief
/// flare at the very moment it arrives.
fn contact(pen: &mut Pen, at: (f32, f32), since_ms: f32, light: &Lighting) {
    let flare = light.level.flare(since_ms);
    let colour = beam::whiter(theme::playhead_fg(), 30 + (flare * 40.0) as u16);
    let bright = 0.35 + flare * light.level.flare_gain() * 2.0;
    beam::floor(pen, at, 0.5 + flare * 0.5, colour, bright, light);
}

/// The lane under the notes in full resolution: each velocity a stem at
/// its note's very start with a dot on top as tall as it is loud, or a
/// controller's values as a filled line; the playhead down through it.
pub(super) fn lane(buf: &Buffer, lane: &super::roll_lane::LanePicture, at: Option<f64>) {
    use super::roll_lane::LaneMarks;
    let area = lane.area;
    pixels::add(buf, area, Takes::Ink, |pen| {
        let (left, top, tall) = (f32::from(area.x), f32::from(area.y), f32::from(area.height));
        let bottom = top + tall;
        let height = |v: u8| (f32::from(v) / 127.0 * tall).max(0.1);
        match &lane.marks {
            LaneMarks::Stems(stems) => {
                for &(x, velocity, dim) in stems {
                    let (x, y) = (left + x as f32, bottom - height(velocity));
                    let (stem, cap) = if dim { (theme::dim_val(), theme::dim_val()) } else { (theme::amber_val(), theme::amber_bright_val()) };
                    pen.shape(Shape::Line { at: [x, y, x, bottom], width: 2.0, ink: Ink::solid(stem) });
                    pen.shape(Shape::Dot { x, y, size: 5.0, ink: Ink::solid(cap) });
                }
            }
            LaneMarks::Bars(values) => {
                let mut x = 0;
                while x < values.len() {
                    let value = values[x];
                    let end = (x + 1..values.len()).find(|&e| values[e] != value).unwrap_or(values.len());
                    if let Some(v) = value {
                        let (x0, x1, y) = (left + x as f32, left + end as f32, bottom - height(v));
                        pen.shape(Shape::Box { at: [x0, y, x1, bottom], inset: 0.0, round: 0.0, hollow: 0.0, ink: Ink::faded(theme::amber_val(), 150) });
                        pen.shape(Shape::Line { at: [x0, y, x1, y], width: 2.0, ink: Ink::solid(theme::amber_bright_val()) });
                    }
                    x = end;
                }
            }
        }
        playhead(pen, left, (top, bottom), at, None);
    });
}

/// One note: its body in the colour its style gave it, a darker edge so
/// notes end to end read apart, a ring when selected, a strike through it
/// when muted.
fn draw_note(pen: &mut Pen, at: [f32; 4], note: &Note) {
    let fill = note.style.fg.unwrap_or(theme::normal_val());
    let body = Ink::faded(fill, if note.maybe { 110 } else { 255 });
    pen.shape(Shape::Box { at, inset: 1.0, round: 2.5, hollow: 0.0, ink: body });
    if note.sounding {
        // Lit from within, brightest along its top, inside its own edges:
        // where it starts and stops stays sharp.
        let inner = [at[0] + 0.15, at[1] + 0.12, at[2] - 0.15, at[3] - 0.12];
        let (top, bottom) = (Ink::faded(theme::lighten(fill, 60), 220), Ink::faded(fill, 0));
        pen.shape(Shape::Shade { at: inner, round: 2.0, top, bottom });
    }
    let (edge, width) = match note.ring {
        Some(ring) => (ring, 2.0),
        None if note.maybe => (fill, 1.0),
        None => (theme::dim_color(fill, 55), 1.0),
    };
    pen.shape(Shape::Box { at, inset: 1.0, round: 2.5, hollow: width, ink: Ink::solid(edge) });
    if note.style.add_modifier.contains(Modifier::CROSSED_OUT) {
        let mid = (at[1] + at[3]) / 2.0;
        pen.shape(Shape::Line { at: [at[0] + 0.3, mid, at[2] - 0.3, mid], width: 1.0, ink: Ink::solid(theme::dim_val()) });
    }
}
