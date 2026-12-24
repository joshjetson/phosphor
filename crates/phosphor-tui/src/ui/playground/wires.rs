//! The chains' wires: every link drawn from the circle it leaves to the one
//! it goes into, as a node editor draws its patch cords.
//!
//! ```text
//!   ⢀⡴⠋⠉⠙⢦⡀     ⢀⡴⠋⠉⠙⢦⡀
//!   ⡇ 0:07 ⢸●───▸⡇  92  ⢸●╮
//!   ⠈⠳⣄⣀⣠⠞⠁     ⠈⠳⣄⣀⣠⠞⠁ │
//!    break  ◖     pads  ◖ │
//!  ▸╰───────────────────╯
//! ```
//!
//! A wire leaves by the port on its circle's right, at the ring's middle
//! row, and comes into the next one's left with an arrowhead — every wire
//! into a circle shares that one arrowhead. Ports level with each other
//! join straight across; otherwise the wire turns once, down or up in the
//! column just past its own port, so it reads as leaving its circle. One
//! going back — a chain coming round — leaves to the right, runs along the
//! nearest row with no circle across its way, and comes into its target
//! from that lane, so a chain that goes round is drawn going round and
//! never hides under a row of circles. No wire turns in another circle's
//! port column. A wire depends on its own two circles and where the
//! circles stand, so moving one never reroutes a wire it has no part in
//! unless it stands in that wire's lane.
//!
//! Wires are drawn under the circles, which clear their room as they are
//! drawn: a wire passing behind a circle is hidden by it, never written
//! over its words. Each is in its chain's colour, every other chain in a
//! dashed line so two wires in one gap stay apart; the links in play —
//! deck A's into the next, the one rehearsed, the one held — in heavy
//! line, so the colour is never the only sign. A wire is a click on its
//! link, as the chain's number is (see [`super::set::chain_mark`]): the
//! links in play are registered last, so where wires cross the cell is
//! theirs.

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
/// the one whose is `to`, rings `w` × `h` cells, in the room `room`;
/// `open(y, x0, x1)` says whether row `y` is free of circles from column
/// `x0` to `x1`, for a wire going back to find its lane.
pub(crate) fn route(
    from: (i32, i32),
    to: (i32, i32),
    (w, h): (u16, u16),
    room: Rect,
    open: impl Fn(i32, i32, i32) -> bool,
) -> Path {
    let (w, h) = (i32::from(w), i32::from(h));
    let mid = h / 2;
    let out = (from.0 + w, from.1 + mid);
    let into = (to.0 - 1, to.1 + mid);
    // The column just past its own port: a gap no port stands in.
    let turn = out.0 + 1;
    if into.0 > out.0 {
        if out.1 == into.1 {
            return Path::of(&[out, into]);
        }
        let x = turn.min(into.0);
        return Path::of(&[out, (x, out.1), (x, into.1), into]);
    }
    // Back round, along the nearest clear row under the lower circle or
    // over the higher one, into the arrow's own column.
    let (left, right) = (into.0, turn);
    let below = from.1.max(to.1) + h + 1;
    let above = from.1.min(to.1) - 1;
    let lane = (0..i32::from(room.height))
        .flat_map(|d| [below + d, above - d])
        .filter(|&y| y >= i32::from(room.y) && y < i32::from(room.bottom()))
        .find(|&y| open(y, left, right))
        .unwrap_or(below);
    Path::of(&[out, (right, out.1), (right, lane), (left, lane), into])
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

const ROUND: [char; 4] = ['\u{256E}', '\u{256F}', '\u{256D}', '\u{2570}'];
const SQUARE_HEAVY: [char; 4] = ['\u{2513}', '\u{251B}', '\u{250F}', '\u{2517}'];
const LIGHT: Lines = Lines { across: '\u{2500}', down: '\u{2502}', turns: ROUND };
const HEAVY: Lines = Lines { across: '\u{2501}', down: '\u{2503}', turns: SQUARE_HEAVY };
const DASHED: Lines = Lines { across: '\u{254C}', down: '\u{254E}', turns: ROUND };
const HEAVY_DASHED: Lines = Lines { across: '\u{254D}', down: '\u{254F}', turns: SQUARE_HEAVY };

/// Every line across, and every line down, of all four styles: what a
/// line the other way crosses.
const ACROSS: [char; 4] = ['\u{2500}', '\u{2501}', '\u{254C}', '\u{254D}'];
const DOWN: [char; 4] = ['\u{2502}', '\u{2503}', '\u{254E}', '\u{254F}'];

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
    /// Every other chain's: a dashed line, so two wires side by side in
    /// one gap stay apart.
    pub(super) dashed: bool,
}

/// The arrowhead a wire ends on.
const ARROW: char = '\u{25B8}';
/// A wire being drawn ends on the pointer with this.
const END: char = '\u{25CF}';

/// Draw `path` in `room` with `ink`; `end` is what it ends on. Each run is
/// cut to the room before it is walked, so a wire to a circle far off the
/// screen costs the cells it shows; a line crossing another the other way
/// makes a cross.
pub(super) fn draw(buf: &mut Buffer, room: Rect, path: &Path, ink: Ink, end: char) {
    let lines = match (ink.live, ink.dashed) {
        (true, false) => &HEAVY,
        (true, true) => &HEAVY_DASHED,
        (false, false) => &LIGHT,
        (false, true) => &DASHED,
    };
    let mut style = Style::default().fg(ink.color);
    if ink.live {
        style = style.add_modifier(Modifier::BOLD);
    }
    let points = path.points();
    let (left, top, right, bottom) = (i32::from(room.x), i32::from(room.y), i32::from(room.right()) - 1, i32::from(room.bottom()) - 1);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let across = a.1 == b.1;
        let (ch, cross) = if across { (lines.across, DOWN) } else { (lines.down, ACROSS) };
        let (x0, x1) = (a.0.min(b.0).max(left), a.0.max(b.0).min(right));
        let (y0, y1) = (a.1.min(b.1).max(top), a.1.max(b.1).min(bottom));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let cell = (x as u16, y as u16);
                let crosses = buf[cell].symbol().chars().next().is_some_and(|c| cross.contains(&c));
                buf[cell].set_char(if crosses { '\u{253C}' } else { ch }).set_style(style);
            }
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
    // Where every circle, the add circle too, is drawn: worked out once a
    // frame, as the chain marks are.
    let cells: Vec<(i32, i32)> = (0..=pg.slots.len()).map(|i| shape.cell(pg.place(i, shape.view.grid, anchor))).collect();
    let at = |i: usize| cells[i];
    let (w, h) = shape.ring_size();
    // Whether row `y` is clear of every circle — its ring, its name and
    // the marks beside them — from column `x0` to `x1`: a pass over the
    // circles for each row a wire going back tries, a few rows a link.
    let open = |y: i32, x0: i32, x1: i32| {
        cells.iter().all(|&(cx, cy)| {
            let clear_rows = y < cy || y > cy + i32::from(h);
            let clear_cols = x1 < cx || x0 > cx + i32::from(w);
            clear_rows || clear_cols
        })
    };
    for in_play in [false, true] {
        for (from, to) in targets.iter().enumerate().filter_map(|(i, t)| Some((i, (*t)?))) {
            if live.contains(&Some(from)) != in_play {
                continue;
            }
            let chain = chains.get(from).copied().flatten().map_or(0, |(c, _)| c - 1);
            let path = route(at(from), at(to), (w, h), shape.grid, open);
            let ink = Ink { color: theme::track_color(chain), live: in_play, dashed: chain % 2 == 1 };
            draw_link(buf, shape.grid, &path, ink, from, hits);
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
    draw(buf, shape.grid, &path, Ink { color, live: true, dashed: false }, END);
}

/// Cell `at`, when it is in `room`.
fn cell_in(room: Rect, (x, y): (i32, i32)) -> Option<(u16, u16)> {
    let inside = x >= i32::from(room.x) && y >= i32::from(room.y) && x < i32::from(room.right()) && y < i32::from(room.bottom());
    inside.then_some((x as u16, y as u16))
}
