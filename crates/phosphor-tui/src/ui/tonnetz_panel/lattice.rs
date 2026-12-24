//! The lattice drawn: triangles tiling the pane, the walk lit on them.
//!
//! The scale follows the pane, so the chord and the ring of triangles round
//! it fill the view, and the chord sits in the middle — the lattice repeats
//! every three thirds up and four fifths across, so wherever the walk goes
//! it is drawn from the copy at the centre.
//!
//! Every triangle is a field of colour: a quiet two-tone tiling at rest,
//! the up triangles a shade off the down; the triangles a key reaches
//! tinted, in the accent for the three flips and the amber for the slides,
//! each with its key and move written inside; the chord's own in the
//! accent, its seventh's partner half way, the steps of the trail in the
//! track's colour, fading. Each terminal cell is sampled at its four
//! quarters, and a cell a side crosses is drawn with the quarter-block that
//! matches, the two colours it holds in front and behind — so the slanted
//! sides are drawn at twice the cell's resolution, not stepped. The path
//! the walk took runs over that in braille, a bead where each step stopped,
//! and the notes sit at the corners.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_core::midi_fx::tonnetz::lattice::{pitch_at, Cell, Triad};
use phosphor_core::midi_fx::tonnetz::walk::{key_between, Move};

use super::super::hit::{HitMap, Target};
use super::super::kit::plot::Dots;
use super::super::kit::{led, put_char, put_str};
use crate::theme;

/// How big the lattice is drawn: cells between two notes along a row, and
/// rows between two rows of notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scale {
    pub w: u16,
    pub h: u16,
}

impl Scale {
    /// The scale for `area`: about four and a half steps across, so the
    /// chord and its neighbours fill the width, and never so tall that
    /// fewer than three rows of triangles show — the chord's, and one
    /// each side. A terminal cell is about twice as tall as it is wide, so
    /// a row is `w · √3/4` cells for triangles that look equilateral.
    pub fn fitting(area: Rect) -> Scale {
        const ROW: f64 = 0.433;
        let mut w = (area.width / 9 * 2).clamp(8, 28);
        let mut h = ((f64::from(w) * ROW).round() as u16).max(2);
        let h_max = (f64::from(area.height.saturating_sub(1)) / 2.8) as u16;
        if h > h_max.max(2) {
            h = h_max.max(2);
            w = ((f64::from(h) / ROW / 2.0).round() as u16 * 2).clamp(8, w);
        }
        Scale { w, h }
    }

    /// Room for a key and its move on two lines inside a triangle.
    fn tall(self) -> bool {
        self.h >= 5
    }
}

/// What the lattice shows.
pub(super) struct Scene<'a> {
    pub chord: Triad,
    /// The chords before it, newest first, as many as the trail knob shows.
    pub trail: &'a [Triad],
    /// The seventh's partner, when sevenths are on.
    pub partner: Option<Triad>,
    pub home: Triad,
    pub hover: Option<Triad>,
    pub sounding: bool,
    pub tc: Color,
    /// The chord's name as the panel writes it.
    pub name: &'a str,
}

/// The pane's frame of reference: where the chord's centre sits on the
/// screen, and the scale.
struct View {
    area: Rect,
    scale: Scale,
    /// The chord's triangle's centre, in lattice units.
    centre: (f64, f64),
}

impl View {
    fn middle(&self) -> (f64, f64) {
        (
            f64::from(self.area.x) + f64::from(self.area.width) / 2.0,
            f64::from(self.area.y) + f64::from(self.area.height) / 2.0,
        )
    }

    /// A lattice point's place on the screen, in cells (fractional).
    fn to_screen(&self, p: (f64, f64)) -> (f64, f64) {
        let (dx, dy) = (p.0 - self.centre.0, p.1 - self.centre.1);
        let (mx, my) = self.middle();
        (mx + (dx + dy / 2.0) * f64::from(self.scale.w), my - dy * f64::from(self.scale.h))
    }

    /// The triangle under a point of the screen, in cells (fractional).
    fn cell_at(&self, sx: f64, sy: f64) -> Cell {
        let (mx, my) = self.middle();
        let dy = (my - sy) / f64::from(self.scale.h);
        let dx = (sx - mx) / f64::from(self.scale.w) - dy / 2.0;
        let (x, y) = (self.centre.0 + dx, self.centre.1 + dy);
        let (fx, fy) = (x.floor(), y.floor());
        Cell { x: fx as i32, y: fy as i32, up: (x - fx) + (y - fy) < 1.0 }
    }

    /// A screen point as a dot of a braille canvas over the area.
    fn dot(&self, p: (f64, f64)) -> (i32, i32) {
        let (sx, sy) = self.to_screen(p);
        (((sx - f64::from(self.area.x)) * 2.0).round() as i32, ((sy - f64::from(self.area.y)) * 4.0).round() as i32)
    }

    /// The lattice points whose notes could land on the screen.
    fn points(&self) -> impl Iterator<Item = (i32, i32)> {
        let rows = f64::from(self.area.height) / f64::from(self.scale.h) / 2.0 + 2.0;
        let cols = f64::from(self.area.width) / f64::from(self.scale.w) / 2.0 + 2.0 + rows / 2.0;
        let (cx, cy) = (self.centre.0.round() as i32, self.centre.1.round() as i32);
        let (rows, cols) = (rows.ceil() as i32, cols.ceil() as i32);
        (cy - rows..=cy + rows).flat_map(move |y| (cx - cols..=cx + cols).map(move |x| (x, y)))
    }
}

/// How a triangle is lit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lit {
    Chord,
    Partner,
    Hover,
    /// A triangle a key reaches: whether by one of the three flips.
    Reach(bool),
    /// A step of the trail, by age (0 the newest).
    Step(usize),
    Rest,
}

/// The quarter-block for a cell whose quarters in front are `mask`: bit 0
/// the top left, 1 the top right, 2 the bottom left, 3 the bottom right.
const QUARTERS: [char; 16] = [
    ' ', '\u{2598}', '\u{259D}', '\u{2580}', '\u{2596}', '\u{258C}', '\u{259E}', '\u{259B}', '\u{2597}', '\u{259A}',
    '\u{2590}', '\u{259C}', '\u{2584}', '\u{2599}', '\u{259F}', '\u{2588}',
];

/// Draw the lattice into `area`, and register every triangle for the
/// mouse.
pub(super) fn draw(buf: &mut Buffer, area: Rect, scene: &Scene, hits: &mut HitMap) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let scale = Scale::fitting(area);
    let here = Cell::nearest(scene.chord, (0.0, 0.0));
    // Centred by its height, not its centroid: a triangle's centroid sits a
    // third of the way up, and the eye centres the shape.
    let (cx, cy) = here.centre();
    let lift = f64::from(here.y) + 0.5 - cy;
    let view = View { area, scale, centre: (cx - lift / 2.0, cy + lift) };
    // The trail's own copies: each placed beside the one after it, so the
    // path is one connected line however the torus folds.
    let mut path = Vec::with_capacity(scene.trail.len() + 1);
    path.push(here);
    for &t in scene.trail {
        let next = Cell::nearest(t, path[path.len() - 1].centre());
        path.push(next);
    }
    let partner = scene.partner.map(|p| here.neighbour(p));
    // The triangles the keys reach from here, each labelled by its first
    // key: eleven at most.
    let reach: Vec<(Cell, u8, Move)> = (1..12u8)
        .filter_map(|key| {
            let mv = Move::of_key(key);
            let to = mv.apply(scene.chord);
            (key_between(scene.chord, to) == Some(key)).then(|| (Cell::nearest(to, here.centre()), key, mv))
        })
        .collect();
    let lit = |cell: Cell| -> Lit {
        if cell == here {
            Lit::Chord
        } else if Some(cell) == partner {
            Lit::Partner
        } else if Some(cell.triad()) == scene.hover {
            Lit::Hover
        } else if let Some(&(_, _, mv)) = reach.iter().find(|(c, _, _)| *c == cell) {
            Lit::Reach(matches!(mv, Move::P | Move::L | Move::R))
        } else if let Some(age) = path.iter().skip(1).position(|&c| c == cell) {
            Lit::Step(age)
        } else {
            Lit::Rest
        }
    };
    // Two triangles that share a side always point opposite ways, so a
    // shade between up and down keeps every side visible, even between two
    // triangles of one kind.
    let shade = |cell: Cell, c: Color| if cell.up { theme::lighten(c, 6) } else { c };
    let ground = |cell: Cell| -> Color {
        match lit(cell) {
            Lit::Chord => theme::lattice_chord(scene.sounding),
            Lit::Partner => theme::lattice_partner(),
            Lit::Hover => theme::lighten(theme::lattice_rest(cell.up), 14),
            Lit::Reach(flip) => shade(cell, theme::lattice_reach(flip)),
            Lit::Step(age) => shade(cell, theme::lattice_step(scene.tc, age, scene.trail.len())),
            Lit::Rest => theme::lattice_rest(cell.up),
        }
    };

    // The fields, a cell at a time from its four quarters, and the
    // triangles for the mouse: a run of cells along a row whose middles lie
    // in one triangle is one place.
    for row in area.top()..area.bottom() {
        let mut run: Option<(u16, Cell)> = None;
        for col in area.left()..=area.right() {
            let middle = (col < area.right()).then(|| view.cell_at(f64::from(col) + 0.5, f64::from(row) + 0.5));
            if let Some((start, c)) = run {
                if Some(c) != middle {
                    hits.add(Rect { x: start, y: row, width: col - start, height: 1 }, Target::Triangle(c.triad().index()));
                    run = None;
                }
            }
            let Some(middle) = middle else { break };
            if run.is_none() {
                run = Some((col, middle));
            }
            let quarters = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .map(|(fx, fy)| ground(view.cell_at(f64::from(col) + fx, f64::from(row) + fy)));
            let back = ground(middle);
            let front = quarters.iter().copied().find(|&c| c != back);
            let (ch, style) = match front {
                None => (' ', Style::default().bg(back)),
                Some(front) => {
                    let mask = quarters.iter().enumerate().filter(|(_, &c)| c == front).fold(0, |m, (i, _)| m | 1 << i);
                    (QUARTERS[mask], Style::default().fg(front).bg(back))
                }
            };
            put_char(buf, col, row, ch, style);
        }
    }

    // The path, oldest step first, brightening toward the chord. A double
    // line where the triangles are big enough to carry one.
    let bg = theme::bg_val();
    let accent = theme::glow().accent;
    let step_ink = |k: usize| theme::lattice_trail(scene.tc, k.saturating_sub(1), scene.trail.len());
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    for (k, pair) in path.windows(2).enumerate().rev() {
        let ink = Style::default().fg(step_ink(k));
        let (from, to) = (view.dot(pair[1].centre()), view.dot(pair[0].centre()));
        dots.line(from, to, ink, 4);
        if scale.h >= 4 {
            dots.line((from.0 + 1, from.1 + 1), (to.0 + 1, to.1 + 1), ink, 4);
        }
    }
    dots.blit(buf, area.x, area.y);
    // A bead where each step stopped, oldest first so a chord walked
    // through twice shows its newest visit.
    for (k, cell) in path.iter().enumerate().skip(1).rev() {
        let (sx, sy) = view.to_screen(cell.centre());
        let (x, y) = (sx.floor(), sy.floor());
        if x >= f64::from(area.left()) && x < f64::from(area.right()) && y >= f64::from(area.top()) && y < f64::from(area.bottom()) {
            if let Some(c) = buf.cell_mut((x as u16, y as u16)) {
                c.set_char('\u{25CF}').set_fg(step_ink(k));
            }
        }
    }

    // The notes at their corners: the chord's three cut out of its field,
    // the rest quieter the further they are from it.
    let flats = |pc: u8| phosphor_app::chords::flat_by_default(pc, None);
    let chord_corners = here.corners();
    let seventh = partner.map(|p| (scene.chord.seventh(), p.corners()));
    let centre = here.centre();
    for (x, y) in view.points() {
        let (sx, sy) = view.to_screen((f64::from(x), f64::from(y)));
        let pc = pitch_at(x, y);
        let name = phosphor_midi::note::pitch_class_spelled(pc, flats(pc));
        let near = phosphor_core::midi_fx::tonnetz::lattice::screen_distance((f64::from(x), f64::from(y)), centre) < 4.0;
        let (text, style) = if chord_corners.contains(&(x, y)) {
            (format!(" {name} "), Style::default().fg(accent).bg(bg).add_modifier(Modifier::BOLD))
        } else if seventh.is_some_and(|(s, corners)| s == pc && corners.contains(&(x, y))) {
            let field = theme::lattice_partner();
            (format!(" {name} "), Style::default().fg(theme::ink_on(field)).bg(field).add_modifier(Modifier::BOLD))
        } else if near {
            (name.to_string(), Style::default().fg(theme::bright_val()))
        } else {
            (name.to_string(), Style::default().fg(theme::normal_val()))
        };
        let width = text.chars().count() as f64;
        let (col, row) = ((sx - width / 2.0 + 0.5).floor(), sy.round());
        if col < f64::from(area.left()) || col + width > f64::from(area.right()) || row < f64::from(area.top()) || row >= f64::from(area.bottom()) {
            continue;
        }
        put_str(buf, col as u16, row as u16, &text, style);
    }

    // On each triangle a key reaches: the key, and its move.
    for &(cell, key, mv) in &reach {
        let field = ground(cell);
        let name = phosphor_midi::note::pitch_class_spelled(key, flats(key));
        let ink = theme::ink_on(field);
        if scale.h >= 10 {
            // Triangles this big take the key in big letters, the move
            // under it.
            let (sx, sy) = view.to_screen(cell.centre());
            let (x, y) = ((sx - f64::from(led::led_width(name)) / 2.0).round(), sy.floor() - 2.0);
            if x >= f64::from(area.left()) && y >= f64::from(area.top()) && y + 3.0 < f64::from(area.bottom()) {
                led::led(buf, x as u16, y as u16, name, ink);
            }
            label(buf, &view, cell, 1, mv.tag(), Style::default().fg(ink));
        } else if scale.tall() {
            let first = if cell.up { 0 } else { -1 };
            label(buf, &view, cell, first, name, Style::default().fg(ink).add_modifier(Modifier::BOLD));
            label(buf, &view, cell, first + 1, mv.tag(), Style::default().fg(ink));
        } else if scale.h >= 3 {
            label(buf, &view, cell, 0, &format!("{name} {}", mv.tag()), Style::default().fg(ink).add_modifier(Modifier::BOLD));
        } else if matches!(mv, Move::P | Move::L | Move::R) {
            label(buf, &view, cell, 0, mv.tag(), Style::default().fg(ink).add_modifier(Modifier::BOLD));
        }
    }
    // Home marked where it is.
    if scene.home != scene.chord {
        let home = Cell::nearest(scene.home, here.centre());
        let dy = match (scale.tall(), home.up) {
            (false, _) => 0,
            (true, true) => 2,
            (true, false) => -2,
        };
        label(buf, &view, home, dy, "\u{25C6}", Style::default().fg(theme::ink_on(ground(home))));
    }
    // The chord's own name in its middle: in big letters where the triangle
    // can hold them.
    let ink = theme::ink_on(theme::lattice_chord(scene.sounding));
    let (sx, sy) = view.to_screen(here.centre());
    let big = led::led_width(scene.name);
    if scale.tall() && f64::from(big) < f64::from(scale.w) * 0.6 {
        let (x, y) = ((sx - f64::from(big) / 2.0).round(), sy.round() - 1.0);
        if x >= f64::from(area.left()) && y >= f64::from(area.top()) && y + 2.0 <= f64::from(area.bottom()) {
            led::led(buf, x as u16, y as u16, scene.name, ink);
        }
    } else if scale.h >= 3 {
        label(buf, &view, here, 0, scene.name, Style::default().fg(ink).add_modifier(Modifier::BOLD));
    }
}

/// A word centred on a triangle's middle, `dy` rows below the row its
/// centre falls on, over the triangle's own field.
fn label(buf: &mut Buffer, view: &View, cell: Cell, dy: i32, text: &str, style: Style) {
    let (sx, sy) = view.to_screen(cell.centre());
    let width = text.chars().count() as f64;
    let (col, row) = ((sx - width / 2.0).round(), sy.floor() + f64::from(dy));
    let area = view.area;
    if col < f64::from(area.left()) || col + width > f64::from(area.right()) || row < f64::from(area.top()) || row >= f64::from(area.bottom()) {
        return;
    }
    for (k, ch) in text.chars().enumerate() {
        if let Some(c) = buf.cell_mut((col as u16 + k as u16, row as u16)) {
            // The field shows through: a cell a side crosses keeps the
            // colour behind it, so the word sits on its triangle's own.
            c.set_char(ch);
            if let Some(fg) = style.fg {
                c.set_fg(fg);
            }
            c.modifier.insert(style.add_modifier);
        }
    }
}
