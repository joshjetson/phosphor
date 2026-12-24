//! The lattice drawn: triangles tiling the pane, the walk lit on them.
//!
//! Every cell of the pane is asked which triangle it lies in — the screen
//! mapped back onto the lattice, a floor and a compare — and takes that
//! triangle's ground: the chord's own in the accent, its seventh's partner
//! half as bright, the trail in the track's colour fading with age, the
//! rest a quiet two-tone tiling, major a shade off minor. The edges between
//! the notes are drawn over that in braille, the path the walk took runs
//! through the trail's centres, and the words go on last: every note at its
//! corner, the chord's three lit, and on each triangle a key reaches, that
//! key and its move.
//!
//! The current chord sits in the middle. The lattice repeats every three
//! thirds up and four fifths across, so the copies of the chord elsewhere
//! on the screen are lit faintly too — the torus, unrolled.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_core::midi_fx::tonnetz::lattice::{pitch_at, Cell, Triad};
use phosphor_core::midi_fx::tonnetz::walk::{key_between, Move};

use super::super::hit::{HitMap, Target};
use super::super::kit::plot::Dots;
use super::super::kit::{put_char, put_str};
use crate::theme;

/// How big the lattice is drawn: cells between two notes along a row, and
/// rows between two rows of notes. Each pair keeps the triangles close to
/// equilateral on a terminal's tall cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scale {
    pub w: u16,
    pub h: u16,
}

impl Scale {
    pub const HUGE: Scale = Scale { w: 12, h: 5 };
    pub const LARGE: Scale = Scale { w: 10, h: 4 };
    pub const MEDIUM: Scale = Scale { w: 8, h: 3 };
    /// Flatter than true: two rows a step is all a small screen can give,
    /// and the notes need the width more than the triangles need the
    /// shape.
    pub const SMALL: Scale = Scale { w: 8, h: 2 };

    /// The largest that shows the chord and a ring of neighbours round it
    /// in `area`.
    pub fn fitting(area: Rect) -> Scale {
        // The biggest only where it still shows two rings of neighbours.
        if area.width >= Self::HUGE.w * 8 && area.height > Self::HUGE.h * 5 {
            return Self::HUGE;
        }
        [Self::LARGE, Self::MEDIUM]
            .into_iter()
            .find(|s| area.width >= s.w * 6 && area.height > s.h * 4)
            .unwrap_or(Self::SMALL)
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
    /// A lattice point's place on the screen, in cells (fractional).
    fn to_screen(&self, p: (f64, f64)) -> (f64, f64) {
        let (dx, dy) = (p.0 - self.centre.0, p.1 - self.centre.1);
        let mid_x = f64::from(self.area.x) + f64::from(self.area.width) / 2.0;
        let mid_y = f64::from(self.area.y) + f64::from(self.area.height) / 2.0;
        (mid_x + (dx + dy / 2.0) * f64::from(self.scale.w), mid_y - dy * f64::from(self.scale.h))
    }

    /// The triangle under a point of the screen, in cells (fractional).
    fn cell_at(&self, sx: f64, sy: f64) -> Cell {
        let mid_x = f64::from(self.area.x) + f64::from(self.area.width) / 2.0;
        let mid_y = f64::from(self.area.y) + f64::from(self.area.height) / 2.0;
        let dy = (mid_y - sy) / f64::from(self.scale.h);
        let dx = (sx - mid_x) / f64::from(self.scale.w) - dy / 2.0;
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
    Rest,
}

/// Draw the lattice into `area`, and register every triangle for the
/// mouse.
pub(super) fn draw(buf: &mut Buffer, area: Rect, scene: &Scene, hits: &mut HitMap) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let scale = Scale::fitting(area);
    let here = Cell::nearest(scene.chord, (0.0, 0.0));
    let view = View { area, scale, centre: here.centre() };
    // The trail's own copies: each placed beside the one after it, so the
    // path is one connected line however the torus folds.
    let mut path = Vec::with_capacity(scene.trail.len() + 1);
    path.push(here);
    for &t in scene.trail {
        let next = Cell::nearest(t, path[path.len() - 1].centre());
        path.push(next);
    }
    let partner = scene.partner.map(|p| here.neighbour(p));
    let lit = |cell: Cell| -> Lit {
        if cell == here {
            return Lit::Chord;
        }
        if Some(cell) == partner {
            return Lit::Partner;
        }
        if Some(cell.triad()) == scene.hover {
            Lit::Hover
        } else {
            Lit::Rest
        }
    };
    let bg = theme::bg_val();
    let accent = theme::glow().accent;
    // The chord's notes and name sit on the accent, written in the ink a
    // lit key takes; the field of dots says whether it sounds.
    let pill = accent;
    // A lit triangle is a field of braille dots — every dot for the chord,
    // a halftone for its seventh's partner or the one under the pointer —
    // so its slanted sides are drawn at dot
    // resolution, where whole cells would step. (ink, which dots, strength)
    let full = |_: i32, _: i32| true;
    let half = |dx: i32, dy: i32| (dx + dy) % 2 == 0;
    let quarter = |dx: i32, dy: i32| dx % 2 == 0 && dy % 2 == 0;
    type Pattern = fn(i32, i32) -> bool;
    let shades = |how: Lit| -> Option<(Color, Pattern, u8)> {
        match how {
            Lit::Chord => {
                let pct = if scene.sounding { 80 } else { 55 };
                Some((theme::blend(bg, accent, pct), full as Pattern, 2))
            }
            Lit::Partner => Some((theme::blend(bg, accent, 50), half as Pattern, 2)),
            Lit::Hover => Some((theme::lighten(bg, 40), quarter as Pattern, 1)),
            Lit::Rest => None,
        }
    };

    // The triangles for the mouse: a run of cells along a row that lie in
    // one triangle is one place. The ground is the background's.
    for row in area.top()..area.bottom() {
        let mut run: Option<(u16, Cell)> = None;
        for col in area.left()..=area.right() {
            let cell = (col < area.right()).then(|| view.cell_at(f64::from(col) + 0.5, f64::from(row) + 0.5));
            if let Some((start, c)) = run {
                if Some(c) != cell {
                    hits.add(Rect { x: start, y: row, width: col - start, height: 1 }, Target::Triangle(c.triad().index()));
                    run = None;
                }
            }
            let Some(cell) = cell else { break };
            if run.is_none() {
                run = Some((col, cell));
            }
            put_char(buf, col, row, ' ', Style::default().bg(bg));
        }
    }

    // The lit triangles' dots, the edges, then the path, in braille. One
    // test a dot: a few thousand floors, once a frame.
    let mut dots = Dots::new(usize::from(area.width), usize::from(area.height));
    for dy in 0..dots.dh() as i32 {
        for dx in 0..dots.dw() as i32 {
            let sx = f64::from(area.x) + (f64::from(dx) + 0.5) / 2.0;
            let sy = f64::from(area.y) + (f64::from(dy) + 0.5) / 4.0;
            if let Some((ink, pattern, strength)) = shades(lit(view.cell_at(sx, sy))) {
                if pattern(dx, dy) {
                    dots.set(dx, dy, Style::default().fg(ink), strength);
                }
            }
        }
    }
    let grid = Style::default().fg(theme::grid_major());
    let chord_corners = here.corners();
    let partner_corners = partner.map(|p| p.corners());
    for (x, y) in view.points() {
        for (nx, ny) in [(x + 1, y), (x, y + 1), (x + 1, y - 1)] {
            let ends = [(x, y), (nx, ny)];
            let on_chord = ends.iter().all(|e| chord_corners.contains(e));
            let on_partner = partner_corners.is_some_and(|c| ends.iter().all(|e| c.contains(e)));
            let (ink, strength) = if on_chord {
                (Style::default().fg(accent), 3)
            } else if on_partner {
                (Style::default().fg(theme::blend(theme::bg_val(), accent, 60)), 2)
            } else {
                (grid, 1)
            };
            let from = view.dot((f64::from(x), f64::from(y)));
            let to = view.dot((f64::from(nx), f64::from(ny)));
            dots.line(from, to, ink, strength);
        }
    }
    // The path, oldest step first, brightening toward the chord; the last
    // step, into the chord itself, in the chord's own colour so it does not
    // stain the lit field it crosses.
    let step_ink = |k: usize| {
        if k == 0 {
            theme::blend(bg, accent, 90)
        } else {
            theme::lattice_trail(scene.tc, k - 1, scene.trail.len())
        }
    };
    // Each step a double line, so it reads as the path rather than one
    // more edge of the lattice.
    for (k, pair) in path.windows(2).enumerate().rev() {
        let ink = Style::default().fg(step_ink(k));
        let (from, to) = (view.dot(pair[1].centre()), view.dot(pair[0].centre()));
        dots.line(from, to, ink, 4);
        if scale.h >= 3 {
            dots.line((from.0 + 1, from.1 + 1), (to.0 + 1, to.1 + 1), ink, 4);
        }
    }
    dots.blit(buf, area.x, area.y);
    // A bead where each step stopped, oldest first so a chord walked
    // through twice shows its newest visit.
    for (k, cell) in path.iter().enumerate().skip(1).rev() {
        let (sx, sy) = view.to_screen(cell.centre());
        let at = (sx.round(), sy.round());
        if area.contains((at.0 as u16, at.1 as u16).into()) && at.0 >= 0.0 && at.1 >= 0.0 {
            put_char(buf, at.0 as u16, at.1 as u16, '\u{25CF}', Style::default().fg(step_ink(k)));
        }
    }

    // The notes at their corners.
    let flats = |pc: u8| phosphor_app::chords::flat_by_default(pc, None);
    let chord_tones = scene.chord.mask();
    let seventh = scene.partner.map(|_| scene.chord.seventh());
    for (x, y) in view.points() {
        let (sx, sy) = view.to_screen((f64::from(x), f64::from(y)));
        let pc = pitch_at(x, y);
        let name = phosphor_midi::note::pitch_class_spelled(pc, flats(pc));
        let on_here = chord_corners.contains(&(x, y));
        let row = sy.round();
        if row < f64::from(area.top()) || row >= f64::from(area.bottom()) {
            continue;
        }
        let row = row as u16;
        let (text, style) = if on_here {
            let text = if scale.h >= 3 { format!(" {name} ") } else { name.to_string() };
            (text, Style::default().fg(theme::key_ink()).bg(pill).add_modifier(Modifier::BOLD))
        } else if Some(pc) == seventh && partner_corners.is_some_and(|c| c.contains(&(x, y))) {
            (name.to_string(), Style::default().fg(accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED))
        } else if chord_tones & 1 << pc != 0 {
            (name.to_string(), Style::default().fg(theme::bright_val()))
        } else {
            (name.to_string(), Style::default().fg(theme::normal_val()))
        };
        let width = text.chars().count() as f64;
        let col = (sx - width / 2.0 + 0.5).floor();
        if col < f64::from(area.left()) || col + width > f64::from(area.right()) {
            continue;
        }
        put_str(buf, col as u16, row, &text, style);
    }

    // On each triangle a key reaches from here: the key, and its move.
    let tall = scale.h >= 3;
    for key in 1..12u8 {
        let mv = Move::of_key(key);
        let target = mv.apply(scene.chord);
        // A move that lands where an earlier key already does is labelled
        // once, by the first.
        if key_between(scene.chord, target) != Some(key) {
            continue;
        }
        let cell = Cell::nearest(target, here.centre());
        let edge = matches!(mv, Move::P | Move::L | Move::R);
        // A small lattice has room for the three flips only, by letter: a
        // key's name there would read as one more note.
        if !tall {
            if edge {
                label(buf, &view, cell, 0, mv.tag(), theme::key_hint());
            }
            continue;
        }
        let name = phosphor_midi::note::pitch_class_spelled(key, flats(key));
        let key_style = if edge {
            theme::key_hint()
        } else {
            Style::default().fg(theme::amber_val())
        };
        // Two lines start a row higher in a triangle pointing up, so
        // neither lands on the row of notes along its base.
        let first = if cell.up { -1 } else { 0 };
        label(buf, &view, cell, first, name, key_style);
        label(buf, &view, cell, first + 1, mv.tag(), theme::muted());
    }
    // Home marked where it is, and the chord's own name in its middle.
    if scene.home != scene.chord {
        let home = Cell::nearest(scene.home, here.centre());
        // Toward its point, clear of the key and move a key's target
        // carries in its middle.
        let dy = match (tall, home.up) {
            (false, _) => 0,
            (true, true) => -2,
            (true, false) => 2,
        };
        label(buf, &view, home, dy, "\u{2302}", Style::default().fg(theme::bright_val()));
    }
    // Too small a triangle has no room for it: the title names it there.
    if tall {
        let name = super::chord_name(scene.chord, scene.partner.is_some(), None);
        let ink = Style::default().fg(theme::key_ink()).bg(pill);
        label(buf, &view, here, 0, &format!(" {name} "), ink.add_modifier(Modifier::BOLD));
    }
}

/// A word centred on a triangle's middle, `dy` rows below the row its
/// centre falls on.
fn label(buf: &mut Buffer, view: &View, cell: Cell, dy: i32, text: &str, style: Style) {
    let (sx, sy) = view.to_screen(cell.centre());
    let width = text.chars().count() as f64;
    let (col, row) = ((sx - width / 2.0).round(), sy.round() + f64::from(dy));
    let area = view.area;
    if col < f64::from(area.left()) || col + width > f64::from(area.right()) || row < f64::from(area.top()) || row >= f64::from(area.bottom()) {
        return;
    }
    // Over the triangle's own ground, unless the word brings its own.
    for (k, ch) in text.chars().enumerate() {
        let at = (col as u16 + k as u16, row as u16);
        if let Some(c) = buf.cell_mut(at) {
            c.set_char(ch);
            if let Some(fg) = style.fg {
                c.set_fg(fg);
            }
            if let Some(bg) = style.bg {
                c.set_bg(bg);
            }
            c.modifier.insert(style.add_modifier);
        }
    }
}
