//! The chains' wires: every link drawn from the circle it leaves to the one
//! it goes into, as a node editor draws its patch cords.
//!
//! ```text
//!   ⢀⡴⠋⠉⠙⢦⡀        ⢀⡴⠋⠉⠙⢦⡀
//!   ⡇ 0:07 ⢸●──╮   ▸⡇  92  ⢸○
//!   ⠈⠳⣄⣀⣠⠞⠁  │   │⠈⠳⣄⣀⣠⠞⠁
//!    break  ◖ ╰───╯  pads  ◖
//! ```
//!
//! A wire leaves by the port on its circle's right, at the ring's middle
//! row, and comes into the next one's left with an arrowhead — every wire
//! into a circle shares that one arrowhead. One going right turns once,
//! down or up in the gap before the circle it goes into; one going back —
//! a chain coming round — leaves to the right, runs under both circles
//! (over them on the screen's last rows) and comes up into its target's
//! left, so a chain that goes round is drawn going round. A wire depends on
//! its own two circles alone, so moving one never moves another's wire.
//!
//! Wires are drawn under the circles, which clear their room as they are
//! drawn: a wire passing behind a circle is hidden by it, never written
//! over its words. Each is in its chain's colour; the links in play — deck
//! A's into the next, the one rehearsed, the one held — in heavy line, so
//! the colour is never the only sign. A wire is a click on its link, as
//! the chain's number is (see [`super::set::chain_mark`]): the links in
//! play are registered last, so where wires cross the cell is theirs.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use phosphor_app::playground::canvas::Way;

use super::super::hit::{HitMap, Spot, Target};
use super::canvas::Shape;
use crate::state::NavState;
use crate::theme;

/// The most points a wire turns at, its two ends included.
const MOST_POINTS: usize = 6;

/// A wire's path: the cells it turns at, from the port it leaves to the
/// arrowhead it ends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Path {
    points: [(i32, i32); MOST_POINTS],
    len: usize,
}

impl Path {
    fn of(points: &[(i32, i32)]) -> Self {
        let mut path = Self { points: [(0, 0); MOST_POINTS], len: 0 };
        // A turn that goes nowhere is no turn.
        for &p in points {
            if path.len == 0 || path.points[path.len - 1] != p {
                path.points[path.len] = p;
                path.len += 1;
            }
        }
        path
    }

    pub(crate) fn points(&self) -> &[(i32, i32)] {
        &self.points[..self.len]
    }
}

/// The path of a wire from the circle whose ring's top left is `from` to
/// the one whose is `to`, rings `w` × `h` cells, in the room `room`.
pub(crate) fn route(from: (i32, i32), to: (i32, i32), (w, h): (u16, u16), room: Rect) -> Path {
    let (w, h) = (i32::from(w), i32::from(h));
    let mid = h / 2;
    let out = (from.0 + w, from.1 + mid);
    let into = (to.0 - 1, to.1 + mid);
    if into.0 > out.0 {
        if out.1 == into.1 {
            return Path::of(&[out, into]);
        }
        // Down or up in the gap before the circle it goes into.
        let x = into.0 - 1;
        return Path::of(&[out, (x, out.1), (x, into.1), into]);
    }
    // Back round: out to the right, under the lower circle's name — or,
    // with no room under it, over the higher one — and up into its left.
    let under = from.1.max(to.1) + h + 1;
    let over = from.1.min(to.1) - 1;
    let lane = if under < i32::from(room.bottom()) || over < i32::from(room.y) { under } else { over };
    let (right, left) = (out.0 + 1, into.0 - 1);
    Path::of(&[out, (right, out.1), (right, lane), (left, lane), (left, into.1), into])
}

/// The way a wire goes from cell `a` to cell `b`.
fn way(a: (i32, i32), b: (i32, i32)) -> Way {
    match (b.0.cmp(&a.0), b.1.cmp(&a.1)) {
        (std::cmp::Ordering::Greater, _) => Way::Right,
        (std::cmp::Ordering::Less, _) => Way::Left,
        (_, std::cmp::Ordering::Greater) => Way::Down,
        _ => Way::Up,
    }
}

/// The line's characters, light or heavy: across, down, and the turn
/// from each way into each other.
struct Lines {
    across: char,
    down: char,
    turns: [char; 4],
}

const LIGHT: Lines = Lines { across: '\u{2500}', down: '\u{2502}', turns: ['\u{256E}', '\u{256F}', '\u{256D}', '\u{2570}'] };
const HEAVY: Lines = Lines { across: '\u{2501}', down: '\u{2503}', turns: ['\u{2513}', '\u{251B}', '\u{250F}', '\u{2517}'] };

impl Lines {
    /// The turn at a corner reached going `from` and left going `to`.
    fn turn(&self, from: Way, to: Way) -> char {
        // ╮ ╯ ╭ ╰, as the corner opens down-left, up-left, down-right,
        // up-right.
        let [down_left, up_left, down_right, up_right] = self.turns;
        match (from, to) {
            (Way::Right, Way::Down) | (Way::Up, Way::Left) => down_left,
            (Way::Right, Way::Up) | (Way::Down, Way::Left) => up_left,
            (Way::Left, Way::Down) | (Way::Up, Way::Right) => down_right,
            (Way::Left, Way::Up) | (Way::Down, Way::Right) => up_right,
            (Way::Left | Way::Right, _) => self.across,
            (Way::Up | Way::Down, _) => self.down,
        }
    }
}

/// How a wire is drawn.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub(super) color: Color,
    /// A link in play: heavy line, bold.
    pub(super) live: bool,
}

/// The arrowhead a wire ends on.
const ARROW: char = '\u{25B8}';
/// A wire being drawn ends on the pointer with this.
const END: char = '\u{25CF}';

/// Draw `path` in `room` with `ink`; `end` is what it ends on. Every cell
/// is clipped to the room, and a line crossing another the other way
/// makes a cross.
pub(super) fn draw(buf: &mut Buffer, room: Rect, path: &Path, ink: Ink, end: char) {
    let lines = if ink.live { &HEAVY } else { &LIGHT };
    let mut style = Style::default().fg(ink.color);
    if ink.live {
        style = style.add_modifier(Modifier::BOLD);
    }
    let points = path.points();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let across = a.1 == b.1;
        let (ch, cross) = if across { (lines.across, ['\u{2502}', '\u{2503}']) } else { (lines.down, ['\u{2500}', '\u{2501}']) };
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs());
        let (sx, sy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        for n in 0..=steps {
            let at = (a.0 + sx * n, a.1 + sy * n);
            let Some(cell) = cell_in(room, at) else { continue };
            let crosses = cross.iter().any(|c| buf[cell].symbol().starts_with(*c));
            buf[cell].set_char(if crosses { '\u{253C}' } else { ch }).set_style(style);
        }
    }
    for k in 1..points.len().saturating_sub(1) {
        let turn = lines.turn(way(points[k - 1], points[k]), way(points[k], points[k + 1]));
        if let Some(cell) = cell_in(room, points[k]) {
            buf[cell].set_char(turn).set_style(style);
        }
    }
    if let Some(cell) = points.last().and_then(|&p| cell_in(room, p)) {
        buf[cell].set_char(end).set_style(style);
    }
}

/// [`draw`] for a link's wire, ending on its arrowhead, and every straight
/// run of it registered as a click on the link out of circle `from`.
pub(super) fn draw_link(buf: &mut Buffer, room: Rect, path: &Path, ink: Ink, from: usize, hits: &mut HitMap) {
    draw(buf, room, path, ink, ARROW);
    for pair in path.points().windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (x0, y0) = (a.0.min(b.0).max(i32::from(room.x)), a.1.min(b.1).max(i32::from(room.y)));
        let (x1, y1) = (a.0.max(b.0).min(i32::from(room.right()) - 1), a.1.max(b.1).min(i32::from(room.bottom()) - 1));
        if x0 <= x1 && y0 <= y1 {
            let rect = Rect::new(x0 as u16, y0 as u16, (x1 - x0 + 1) as u16, (y1 - y0 + 1) as u16);
            hits.add(rect, Target::Playground(Spot::Link(from)));
        }
    }
}

/// The links a frame draws: the circle each circle leads into, each
/// circle's chain and place in it, and the circles whose links are in
/// play.
pub(super) struct Links<'a> {
    pub(super) targets: &'a [Option<usize>],
    pub(super) chains: &'a [Option<(usize, usize)>],
    pub(super) live: [Option<usize>; 3],
}

/// Every link's wire, under the circles: from each circle to its target,
/// in its chain's colour; those in play heavy and last, so the cells where
/// wires cross are theirs. One pass over the links for each.
pub(super) fn draw_links(buf: &mut Buffer, shape: &Shape, nav: &NavState, links: &Links, hits: &mut HitMap) {
    let Links { targets, chains, live } = *links;
    let (pg, anchor) = (&nav.playground, nav.playground_screen.anchor);
    let at = |i: usize| shape.cell(pg.place(i, shape.view.grid, anchor));
    for in_play in [false, true] {
        for (from, to) in targets.iter().enumerate().filter_map(|(i, t)| Some((i, (*t)?))) {
            if live.contains(&Some(from)) != in_play {
                continue;
            }
            let chain = chains.get(from).copied().flatten().map_or(0, |(c, _)| c - 1);
            let path = route(at(from), at(to), shape.ring_size(), shape.grid);
            draw_link(buf, shape.grid, &path, Ink { color: theme::track_color(chain), live: in_play }, from, hits);
        }
    }
}

/// A wire being drawn from circle `from`'s port, ring at `ring`, to the
/// pointer's cell `to`: across, then down or up to it.
pub(super) fn draw_loose(buf: &mut Buffer, shape: &Shape, ring: (i32, i32), to: (u16, u16), color: Color) {
    let (w, h) = shape.ring_size();
    let out = (ring.0 + i32::from(w), ring.1 + i32::from(h) / 2);
    let to = (i32::from(to.0), i32::from(to.1));
    let path = Path::of(&[out, (to.0, out.1), to]);
    draw(buf, shape.grid, &path, Ink { color, live: true }, END);
}

/// Cell `at`, when it is in `room`.
fn cell_in(room: Rect, (x, y): (i32, i32)) -> Option<(u16, u16)> {
    let inside = x >= i32::from(room.x) && y >= i32::from(room.y) && x < i32::from(room.right()) && y < i32::from(room.bottom());
    inside.then_some((x as u16, y as u16))
}
