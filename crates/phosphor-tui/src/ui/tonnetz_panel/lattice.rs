//! The lattice drawn: triangles tiling the pane, the walk lit on them.
//!
//! Two views of the one lattice. The walk's keeps the chord in the middle,
//! the triangles equilateral, and scales so the chord and the triangles
//! the keys reach fill the view — the lattice repeats every three thirds
//! up and four fifths across, so wherever the walk goes it is drawn from
//! the copy at the centre. The pads' is the grid itself: square, a note at
//! each pad, the triangles between them the chords three pads make. The
//! grid mode's patch of the keyboard is drawn with the same pieces (see
//! [`super::grid`]).
//!
//! Every triangle is a field of colour: a quiet two-tone tiling at rest,
//! the up triangles a shade off the down; the triangles a key reaches
//! tinted, in the accent for the three flips and the amber for the rest,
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

use phosphor_core::midi_fx::tonnetz::colour::Colour;
use phosphor_core::midi_fx::tonnetz::lattice::{pitch_at, screen_distance, Cell, Triad};

use super::super::hit::{HitMap, Target};
use super::super::kit::plot::Dots;
use super::super::kit::{led, put_char, put_str};
use crate::theme;

/// How big the walk's lattice is drawn: cells between two notes along a
/// row, and rows between two rows of notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scale {
    pub w: u16,
    pub h: u16,
}

impl Scale {
    /// The scale for `area`, about `steps` steps across — four and a half
    /// puts the chord and the triangles one move away in the width; the
    /// layers that reach further ask for more — and never so tall that
    /// fewer than three rows of triangles show. A terminal cell is about
    /// twice as tall as it is wide, so a row is `w · √3/4` cells for
    /// triangles that look equilateral.
    pub fn fitting(area: Rect, steps: f64) -> Scale {
        const ROW: f64 = 0.433;
        // Even, so a triangle's apex falls on a cell.
        let mut w = (((f64::from(area.width) / (steps * 2.0)).floor() as u16) * 2).clamp(8, 28);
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

/// A triangle a key reaches: where it lands, the key's name and its tag,
/// and whether it is one of the three flips, tinted warm.
pub(super) struct Mark {
    pub to: Triad,
    pub key: &'static str,
    pub tag: String,
    pub warm: bool,
}

/// The pad grid, for the pads' view: its size, the note the bottom-left
/// pad plays, the note each pad sends, and the pads down now.
pub(super) struct PadScene {
    pub cols: u8,
    pub rows: u8,
    pub corner: u8,
    pub notes: [[Option<u8>; 8]; 8],
    /// One bit a pad, column + 8 × row.
    pub pressed: u64,
    /// The pitch classes the pads down play.
    pub held: u16,
    /// The pitch classes sounding.
    pub sounding: u16,
}

/// What the lattice shows.
pub(super) struct Scene<'a> {
    pub chord: Triad,
    /// The chords before it, newest first, as many as the trail knob shows.
    pub trail: &'a [Triad],
    /// The seventh's partner, when the chord has one.
    pub partner: Option<Triad>,
    pub home: Triad,
    /// The colour a chord landing plainly sounds in: the chord knob's.
    pub base: Colour,
    pub hover: Option<Triad>,
    pub sounding: bool,
    pub tc: Color,
    /// The chord's name as the panel writes it.
    pub name: &'a str,
    /// The triangles the keys of the layer in play reach.
    pub marks: &'a [Mark],
    /// Steps across the view: how far out the marks reach.
    pub steps: f64,
}

/// The pane's frame of reference: where its centre sits on the lattice,
/// how big a step is, and how far each row up leans right — half a step
/// for the walk's equilateral triangles, none for the pads' squares.
pub(super) struct View {
    pub area: Rect,
    pub w: f64,
    pub h: f64,
    pub shear: f64,
    /// The lattice point at the middle of the area.
    pub centre: (f64, f64),
}

impl View {
    fn middle(&self) -> (f64, f64) {
        (
            f64::from(self.area.x) + f64::from(self.area.width) / 2.0,
            f64::from(self.area.y) + f64::from(self.area.height) / 2.0,
        )
    }

    /// A lattice point's place on the screen, in cells (fractional).
    pub fn to_screen(&self, p: (f64, f64)) -> (f64, f64) {
        let (dx, dy) = (p.0 - self.centre.0, p.1 - self.centre.1);
        let (mx, my) = self.middle();
        (mx + (dx + dy * self.shear) * self.w, my - dy * self.h)
    }

    /// The triangle under a point of the screen, in cells (fractional).
    fn cell_at(&self, sx: f64, sy: f64) -> Cell {
        let (mx, my) = self.middle();
        let dy = (my - sy) / self.h;
        let dx = (sx - mx) / self.w - dy * self.shear;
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
        let rows = f64::from(self.area.height) / self.h / 2.0 + 2.0;
        let cols = f64::from(self.area.width) / self.w / 2.0 + 2.0 + rows / 2.0;
        let (cx, cy) = (self.centre.0.round() as i32, self.centre.1.round() as i32);
        let (rows, cols) = (rows.ceil() as i32, cols.ceil() as i32);
        (cy - rows..=cy + rows).flat_map(move |y| (cx - cols..=cx + cols).map(move |x| (x, y)))
    }

    /// Whether a span of `width` cells from `col` on `row` lies inside.
    fn holds(&self, col: f64, row: f64, width: f64) -> bool {
        let a = self.area;
        col >= f64::from(a.left()) && col + width <= f64::from(a.right()) && row >= f64::from(a.top()) && row < f64::from(a.bottom())
    }
}

/// How a triangle is lit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lit {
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

/// Two triangles that share a side always point opposite ways, so a shade
/// between up and down keeps every side visible, even between two
/// triangles of one kind.
fn shade(cell: Cell, c: Color) -> Color {
    if cell.up { theme::lighten(c, 6) } else { c }
}

/// The field a triangle lit `lit` is painted.
pub(super) fn ground_of(cell: Cell, lit: Lit, sounding: bool, tc: Color, trail: usize) -> Color {
    match lit {
        Lit::Chord => theme::lattice_chord(sounding),
        Lit::Partner => theme::lattice_partner(),
        Lit::Hover => theme::lighten(theme::lattice_rest(cell.up), 14),
        Lit::Reach(flip) => shade(cell, theme::lattice_reach(flip)),
        Lit::Step(age) => shade(cell, theme::lattice_step(tc, age, trail)),
        Lit::Rest => theme::lattice_rest(cell.up),
    }
}

/// The fields, a cell at a time from its four quarters, and the triangles
/// for the mouse: a run of cells along a row whose middles lie in one
/// triangle is one place. `ground` is `None` off the lattice drawn, where
/// the pane's own background shows and nothing is clicked.
pub(super) fn fill(buf: &mut Buffer, view: &View, ground: &dyn Fn(Cell) -> Option<Color>, target: &dyn Fn(Cell) -> Option<Target>, hits: &mut HitMap) {
    let area = view.area;
    let bg = theme::bg_val();
    for row in area.top()..area.bottom() {
        let mut run: Option<(u16, Cell)> = None;
        for col in area.left()..=area.right() {
            let middle = (col < area.right()).then(|| view.cell_at(f64::from(col) + 0.5, f64::from(row) + 0.5));
            if let Some((start, c)) = run {
                if Some(c) != middle {
                    if let Some(t) = target(c) {
                        hits.add(Rect { x: start, y: row, width: col - start, height: 1 }, t);
                    }
                    run = None;
                }
            }
            let Some(middle) = middle else { break };
            if run.is_none() {
                run = Some((col, middle));
            }
            let quarters = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .map(|(fx, fy)| ground(view.cell_at(f64::from(col) + fx, f64::from(row) + fy)).unwrap_or(bg));
            let back = ground(middle).unwrap_or(bg);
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
}

/// A note at a lattice point: centred on it, cut to nothing where it would
/// leave the area.
pub(super) fn note_at(buf: &mut Buffer, view: &View, p: (i32, i32), text: &str, style: Style) {
    let (sx, sy) = view.to_screen((f64::from(p.0), f64::from(p.1)));
    let width = text.chars().count() as f64;
    let (col, row) = ((sx - width / 2.0 + 0.5).floor(), sy.round());
    if view.holds(col, row, width) {
        put_str(buf, col as u16, row as u16, text, style);
    }
}

/// A note's name, flat or sharp the way its key signature writes it.
pub(super) fn spelled(pc: u8) -> &'static str {
    phosphor_midi::note::pitch_class_spelled(pc, phosphor_app::chords::flat_by_default(pc, None))
}

/// The chord's name in its triangle's middle: in big letters where the
/// triangle can hold them, a word where it is only a few rows, nothing
/// smaller.
pub(super) fn name_in(buf: &mut Buffer, view: &View, cell: Cell, name: &str, ink: Color, room: f64) {
    let (sx, sy) = view.to_screen(cell.centre());
    let big = led::led_width(name);
    if view.h >= 5.0 && f64::from(big) < room {
        let (x, y) = ((sx - f64::from(big) / 2.0).round(), sy.round() - 1.0);
        if x >= f64::from(view.area.left()) && y >= f64::from(view.area.top()) && y + 2.0 <= f64::from(view.area.bottom()) {
            led::led(buf, x as u16, y as u16, name, ink);
        }
    } else if view.h >= 3.0 {
        label(buf, view, cell, 0, name, Style::default().fg(ink).add_modifier(Modifier::BOLD));
    }
}

/// Draw the walk's lattice into `area`, and register every triangle for
/// the mouse.
pub(super) fn draw(buf: &mut Buffer, area: Rect, scene: &Scene, hits: &mut HitMap) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let scale = Scale::fitting(area, scene.steps);
    let here = Cell::nearest(scene.chord, (0.0, 0.0));
    // Centred by its height, not its centroid: a triangle's centroid sits a
    // third of the way up, and the eye centres the shape.
    let (cx, cy) = here.centre();
    let lift = f64::from(here.y) + 0.5 - cy;
    let view =
        View { area, w: f64::from(scale.w), h: f64::from(scale.h), shear: 0.5, centre: (cx - lift / 2.0, cy + lift) };
    // The trail's own copies: each placed beside the one after it, so the
    // path is one connected line however the torus folds.
    let mut path = Vec::with_capacity(scene.trail.len() + 1);
    path.push(here);
    for &t in scene.trail {
        let next = Cell::nearest(t, path[path.len() - 1].centre());
        path.push(next);
    }
    let partner = scene.partner.map(|p| here.neighbour(p));
    // The triangles the keys reach from here, each by the copy nearest.
    let reach: Vec<(Cell, &Mark)> =
        scene.marks.iter().filter(|m| m.to != scene.chord).map(|m| (Cell::nearest(m.to, here.centre()), m)).collect();
    let lit = |cell: Cell| -> Lit {
        if cell == here {
            Lit::Chord
        } else if Some(cell) == partner {
            Lit::Partner
        } else if Some(cell.triad()) == scene.hover {
            Lit::Hover
        } else if let Some((_, m)) = reach.iter().find(|(c, _)| *c == cell) {
            Lit::Reach(m.warm)
        } else if let Some(age) = path.iter().skip(1).position(|&c| c == cell) {
            Lit::Step(age)
        } else {
            Lit::Rest
        }
    };
    let ground = |cell: Cell| ground_of(cell, lit(cell), scene.sounding, scene.tc, scene.trail.len());
    fill(buf, &view, &|c| Some(ground(c)), &|c| Some(Target::Triangle(c.triad().index())), hits);

    // The path, oldest step first, brightening toward the chord. A double
    // line where the triangles are big enough to carry one.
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
        if view.holds(x, y, 1.0) {
            if let Some(c) = buf.cell_mut((x as u16, y as u16)) {
                c.set_char('\u{25CF}').set_fg(step_ink(k));
            }
        }
    }

    // The notes at their corners: the chord's three cut out of its field,
    // the rest quieter the further they are from it.
    let bg = theme::bg_val();
    let chord_corners = here.corners();
    let seventh = partner.map(|p| (scene.chord.seventh(), p.corners()));
    let centre = here.centre();
    for (x, y) in view.points() {
        let pc = pitch_at(x, y);
        let name = spelled(pc);
        let near = screen_distance((f64::from(x), f64::from(y)), centre) < 4.0;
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
        note_at(buf, &view, (x, y), &text, style);
    }

    // On each triangle a key reaches: the key, and its move.
    for &(cell, m) in &reach {
        let field = ground(cell);
        let ink = theme::ink_on(field);
        if scale.h >= 10 {
            // Triangles this big take the key in big letters, the move
            // under it.
            let (sx, sy) = view.to_screen(cell.centre());
            let (x, y) = ((sx - f64::from(led::led_width(m.key)) / 2.0).round(), sy.floor() - 2.0);
            if x >= f64::from(area.left()) && y >= f64::from(area.top()) && y + 3.0 < f64::from(area.bottom()) {
                led::led(buf, x as u16, y as u16, m.key, ink);
            }
            label(buf, &view, cell, 1, &m.tag, Style::default().fg(ink));
        } else if scale.tall() {
            let first = if cell.up { 0 } else { -1 };
            label(buf, &view, cell, first, m.key, Style::default().fg(ink).add_modifier(Modifier::BOLD));
            label(buf, &view, cell, first + 1, &m.tag, Style::default().fg(ink));
        } else if scale.h >= 3 {
            label(buf, &view, cell, 0, &format!("{} {}", m.key, m.tag), Style::default().fg(ink).add_modifier(Modifier::BOLD));
        } else if m.warm {
            label(buf, &view, cell, 0, &m.tag, Style::default().fg(ink).add_modifier(Modifier::BOLD));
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
    let ink = theme::ink_on(theme::lattice_chord(scene.sounding));
    name_in(buf, &view, here, scene.name, ink, f64::from(scale.w) * 0.6);
}

/// Draw the pad grid into `area` — every pad a note at its place, the
/// triangles between them lit where the pads down make a chord — and
/// register every triangle for the mouse by its three pads.
pub(super) fn draw_pads(buf: &mut Buffer, area: Rect, scene: &Scene, pads: &PadScene, hits: &mut HitMap) {
    if area.width < 8 || area.height < 3 || pads.cols < 2 || pads.rows < 2 {
        return;
    }
    let (cols, rows) = (f64::from(pads.cols - 1), f64::from(pads.rows - 1));
    // A pad is square, and a cell twice as tall as it is wide: a step
    // across is about twice a step up, the grid as big as the area lets.
    // Whole cells, so every row and column of pads sits evenly.
    let h = ((f64::from(area.height) - 1.0) / rows).min((f64::from(area.width) - 5.0) / cols / 2.2).floor().max(1.0);
    let w = ((f64::from(area.width) - 5.0) / cols).min(h * 3.4).floor().max(3.0);
    let x0 = phosphor_core::midi_fx::tonnetz::pads::corner_point(pads.corner);
    // Centred where it fits; where it does not, held by its bottom-left
    // pad — the start chord's corner, where a hand begins — so what is cut
    // is the far side.
    let mid = (f64::from(area.x) + f64::from(area.width) / 2.0, f64::from(area.y) + f64::from(area.height) / 2.0);
    let cx = if cols * w + 4.0 <= f64::from(area.width) {
        f64::from(x0) + cols / 2.0
    } else {
        f64::from(x0) + (mid.0 - f64::from(area.x) - 2.0) / w
    };
    let cy = if rows * h + 1.0 <= f64::from(area.height) { rows / 2.0 } else { (f64::from(area.bottom()) - 1.0 - mid.1) / h };
    let view = View { area, w, h, shear: 0.0, centre: (cx, cy) };
    let pad = |cell_point: (i32, i32)| -> Option<(u8, u8)> {
        let (c, r) = (cell_point.0 - x0, cell_point.1);
        (c >= 0 && r >= 0 && c < i32::from(pads.cols) && r < i32::from(pads.rows)).then_some((c as u8, r as u8))
    };
    let pressed = |p: (u8, u8)| pads.pressed & 1 << (p.0 + 8 * p.1) != 0;
    let inside = |cell: Cell| cell.x >= x0 && cell.x < x0 + i32::from(pads.cols) - 1 && cell.y >= 0 && cell.y < i32::from(pads.rows) - 1;
    let corners = |cell: Cell| cell.corners().map(pad);
    let lit = |cell: Cell| -> Lit {
        let pads_of = corners(cell);
        if pads_of.iter().all(|p| p.is_some_and(pressed)) {
            Lit::Chord
        } else if Some(cell.triad()) == scene.hover {
            Lit::Hover
        } else if cell.triad().mask() & !pads.sounding == 0 {
            // The same chord elsewhere on the grid: the lattice repeats.
            Lit::Partner
        } else {
            Lit::Rest
        }
    };
    let ground = |cell: Cell| inside(cell).then(|| ground_of(cell, lit(cell), scene.sounding, scene.tc, 0));
    let target = |cell: Cell| {
        if !inside(cell) {
            return None;
        }
        let notes = corners(cell).map(|p| p.and_then(|(c, r)| pads.notes[usize::from(r)][usize::from(c)]));
        Some(Target::PadTriangle([notes[0]?, notes[1]?, notes[2]?]))
    };
    fill(buf, &view, &ground, &target, hits);

    // The chords the pads down make, named in their triangles.
    for y in 0..i32::from(pads.rows) - 1 {
        for x in x0..x0 + i32::from(pads.cols) - 1 {
            for up in [true, false] {
                let cell = Cell { x, y, up };
                if lit(cell) == Lit::Chord {
                    // The chord knob colours a triad the pads hold exactly;
                    // pads holding more sound as they are.
                    let triad = cell.triad();
                    let colour = if pads.held == triad.mask() { scene.base } else { Colour::Plain };
                    let name = super::chord_name(triad, colour, scene.home, None);
                    let ink = theme::ink_on(ground_of(cell, Lit::Chord, scene.sounding, scene.tc, 0));
                    name_in(buf, &view, cell, &name, ink, w * 0.5);
                }
            }
        }
    }

    // A note on every pad: the pads down cut out in the accent, a note
    // sounding elsewhere on the grid in the partner's tint.
    let accent = theme::glow().accent;
    let bg = theme::bg_val();
    for r in 0..pads.rows {
        for c in 0..pads.cols {
            let p = (x0 + i32::from(c), i32::from(r));
            let pc = phosphor_core::midi_fx::tonnetz::pads::pad_pitch(pads.corner, (c, r));
            // Pads closer than a padded name sit bare.
            let text = if w >= 5.0 { format!(" {} ", spelled(pc)) } else { spelled(pc).to_string() };
            let style = if pressed((c, r)) {
                Style::default().fg(theme::ink_on(accent)).bg(accent).add_modifier(Modifier::BOLD)
            } else if pads.sounding & 1 << pc != 0 {
                let field = theme::lattice_partner();
                Style::default().fg(theme::ink_on(field)).bg(field).add_modifier(Modifier::BOLD)
            } else {
                // A pad at rest: a key cap a shade off the field, the
                // corner — where the start chord's root sits — in bold.
                let style = Style::default().fg(theme::bright_val()).bg(theme::lighten(bg, 10));
                if (c, r) == (0, 0) { style.add_modifier(Modifier::BOLD) } else { style }
            };
            note_at(buf, &view, p, &text, style);
        }
    }
}

/// A word centred on a triangle's middle, `dy` rows below the row its
/// centre falls on, over the triangle's own field.
pub(super) fn label(buf: &mut Buffer, view: &View, cell: Cell, dy: i32, text: &str, style: Style) {
    let (sx, sy) = view.to_screen(cell.centre());
    let width = text.chars().count() as f64;
    let (col, row) = ((sx - width / 2.0).round(), sy.floor() + f64::from(dy));
    if !view.holds(col, row, width) {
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
