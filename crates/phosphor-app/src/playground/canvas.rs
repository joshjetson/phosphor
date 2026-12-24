//! Where the circles stand: a canvas the player lays them out on, as the
//! boxes of a node editor are laid out, and the wires of their chains run
//! between.
//!
//! A place is in the canvas's own units — one across is a cell at the
//! smallest circle, one down a row of it — so a layout keeps its shape at
//! every circle size: the screen draws a unit as many cells as its size
//! is larger. A circle takes [`PITCH`] of them: its ring, its name under
//! it and the gap beside it.
//!
//! A song that has never had a circle moved keeps no places at all: its
//! circles stand in a grid in their order, as they always did, laid by
//! [`Grid`]. The first move pins every circle where it is drawn, the move
//! itself in the same undo step, so undoing it brings the grid back
//! exactly. From then on every circle has a place — all or none, never a
//! mix — and a new one lands beside the circle the cursor was on.

use super::PlaygroundState;

/// A place on the canvas, in its units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Place {
    pub x: u16,
    pub y: u16,
}

impl Place {
    #[must_use]
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    /// This place moved `dx` across and `dy` down, held on the canvas.
    #[must_use]
    pub fn moved(self, dx: i32, dy: i32) -> Self {
        let held = |v: u16, d: i32| (i32::from(v) + d).clamp(0, i32::from(FARTHEST)) as u16;
        Self { x: held(self.x, dx), y: held(self.y, dy) }
    }
}

/// The room one circle takes on the canvas: its ring and name, and the
/// gap beside it where its wire leaves and the next one's arrives.
pub const PITCH: Place = Place { x: 8, y: 4 };

/// The unit kept free beside a circle put down, across: its neighbours'
/// wires run there. Circles never moved keep the grid's packing.
const GUTTER: u16 = 1;

/// The farthest a place goes, across or down: far past any screen, short
/// of anything that could overflow on the way to one.
const FARTHEST: u16 = 4000;

/// The new circle beside another is looked for along its row and the rows
/// under it, this many circles across and down.
const SPARE_SEARCH: u16 = 8;

/// How far from where it was dropped a circle that landed on another is
/// moved to, at the most, in units across and down.
const NUDGE_REACH: (i32, i32) = (24, 12);

/// How circles with no place of their own stand: a grid of `cols` across,
/// in their order, from `from` — where the screen centres them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub cols: usize,
    pub from: Place,
}

impl Default for Grid {
    fn default() -> Self {
        Self { cols: 1, from: Place::default() }
    }
}

impl Grid {
    /// The place of the `index`th cell of the grid.
    #[must_use]
    pub fn place(self, index: usize) -> Place {
        let cols = self.cols.max(1);
        let (col, row) = ((index % cols) as u16, (index / cols) as u16);
        Place {
            x: self.from.x.saturating_add(col.saturating_mul(PITCH.x)),
            y: self.from.y.saturating_add(row.saturating_mul(PITCH.y)),
        }
    }
}

/// A way the cursor walks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// Whether circles at `a` and `b` would cover each other.
fn overlap(a: Place, b: Place) -> bool {
    a.x.abs_diff(b.x) < PITCH.x && a.y.abs_diff(b.y) < PITCH.y
}

impl PlaygroundState {
    /// Whether the circles have places of their own — whether one has
    /// ever been moved.
    #[must_use]
    pub fn pinned(&self) -> bool {
        self.slots.iter().any(|s| s.at.is_some())
    }

    /// Where circle `index` stands: its own place, or its cell of `grid`.
    /// One past the last is the add circle, where the next one lands —
    /// beside circle `anchor`.
    #[must_use]
    pub fn place(&self, index: usize, grid: Grid, anchor: usize) -> Place {
        match self.slots.get(index) {
            Some(slot) => slot.at.unwrap_or_else(|| grid.place(index)),
            None => self.spare(grid, anchor),
        }
    }

    /// Where a new circle lands: in the grid, the cell after the last; on
    /// a canvas, the first free place right of circle `anchor` along its
    /// row, then along the rows under it, so it lands where the player is
    /// working. A few dozen circles, a few dozen looks each.
    #[must_use]
    pub fn spare(&self, grid: Grid, anchor: usize) -> Place {
        if !self.pinned() {
            return grid.place(self.slots.len());
        }
        let last = self.slots.len().saturating_sub(1);
        let from = self.slots.get(anchor.min(last)).and_then(|s| s.at).unwrap_or_default();
        for row in 0..SPARE_SEARCH {
            for col in u16::from(row == 0)..=SPARE_SEARCH {
                let at = Place { x: from.x + col * PITCH.x, y: from.y + row * PITCH.y };
                if !self.covered(at, None) {
                    return at;
                }
            }
        }
        self.under_everything()
    }

    /// The first place under every circle, at the left of the leftmost:
    /// always free.
    fn under_everything(&self) -> Place {
        let placed = self.slots.iter().filter_map(|s| s.at);
        let x = placed.clone().map(|p| p.x).min().unwrap_or(0);
        let y = placed.map(|p| p.y + PITCH.y).max().unwrap_or(0);
        Place { x, y }
    }

    /// How far the canvas reaches, across and down: past every circle and
    /// the add circle. One pass over the circles.
    #[must_use]
    pub fn extent(&self, grid: Grid, anchor: usize) -> Place {
        (0..=self.slots.len()).map(|i| self.place(i, grid, anchor)).fold(Place::default(), |far, p| Place {
            x: far.x.max(p.x + PITCH.x),
            y: far.y.max(p.y + PITCH.y),
        })
    }

    /// Whether a circle at `at` would cover one already there — but
    /// `except`, the one being moved.
    fn covered(&self, at: Place, except: Option<usize>) -> bool {
        self.slots.iter().enumerate().any(|(i, s)| Some(i) != except && s.at.is_some_and(|p| overlap(p, at)))
    }

    /// Every circle given the place `grid` draws it at: the first move's
    /// first half.
    fn pin(&mut self, grid: Grid) {
        if self.pinned() {
            return;
        }
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.at = Some(grid.place(i));
        }
    }

    /// Circle `index` moved to `to` — by a key or the pointer, the same
    /// for both: the circles pinned first if they stood in the grid.
    /// Where it lands for good is [`PlaygroundState::land`]'s. A move to
    /// where it stands is none: nothing is pinned, nothing changes for an
    /// undo step to keep. Answers whether it moved.
    pub fn move_circle(&mut self, index: usize, to: Place, grid: Grid) -> bool {
        let to = to.moved(0, 0);
        if index >= self.slots.len() || self.place(index, grid, 0) == to {
            return false;
        }
        self.pin(grid);
        self.slots[index].at = Some(to);
        true
    }

    /// Whether circle `index` put down at `at` would cover another, or
    /// stand right against one across: a circle put down keeps a unit of
    /// [`GUTTER`] beside its neighbours, so the wires between them have a
    /// column of their own.
    fn crowded(&self, at: Place, index: usize) -> bool {
        self.slots.iter().enumerate().any(|(i, s)| {
            i != index && s.at.is_some_and(|p| p.x.abs_diff(at.x) < PITCH.x + GUTTER && p.y.abs_diff(at.y) < PITCH.y)
        })
    }

    /// Where circle `index` would land if it were put down now: where it
    /// is, or — on or against another — the free place nearest it.
    #[must_use]
    pub fn landing(&self, index: usize) -> Option<Place> {
        let at = self.slots.get(index)?.at?;
        Some(if self.crowded(at, index) { self.free_near(at, index) } else { at })
    }

    /// Circle `index` put down: moved off any circle it covers to the
    /// nearest free place. Answers where it landed.
    pub fn land(&mut self, index: usize) -> Option<Place> {
        let at = self.landing(index)?;
        self.slots[index].at = Some(at);
        Some(at)
    }

    /// The free place nearest `want` for circle `index` — a row counting
    /// as two cells, as it is drawn — the same one every time: ties go to
    /// the upper, then the left. Looked for within [`NUDGE_REACH`], else
    /// under everything.
    fn free_near(&self, want: Place, index: usize) -> Place {
        let (rx, ry) = NUDGE_REACH;
        let mut best: Option<(i32, Place)> = None;
        for dy in -ry..=ry {
            for dx in -rx..=rx {
                let (x, y) = (i32::from(want.x) + dx, i32::from(want.y) + dy);
                if x < 0 || y < 0 {
                    continue;
                }
                let cost = dx * dx + 4 * dy * dy;
                if best.is_some_and(|(b, _)| b <= cost) {
                    continue;
                }
                let at = Place { x: x as u16, y: y as u16 };
                if !self.crowded(at, index) {
                    best = Some((cost, at));
                }
            }
        }
        best.map_or_else(|| self.under_everything(), |(_, at)| at)
    }

    /// The circle nearest circle `from` the way `way` goes — the add
    /// circle, one past the last, among them: inside a cone of under 45°
    /// that way, so a row's h and l never leave it for a circle on the
    /// slant, the nearest along it with being off it counted double. Up
    /// and down with nothing in the cone take the nearest that way at all,
    /// as the grid's short last row did; nothing that way at all is
    /// `None`. A pass over the circles, a key's worth.
    #[must_use]
    pub fn nearest(&self, from: usize, way: Way, grid: Grid, anchor: usize) -> Option<usize> {
        let here = self.place(from, grid, anchor);
        // Cells, a row being two of them as it is drawn.
        let (hx, hy) = (i32::from(here.x), i32::from(here.y) * 2);
        let pick = |cone: bool| {
            (0..=self.slots.len())
                .filter(|&i| i != from)
                .filter_map(|i| {
                    let p = self.place(i, grid, anchor);
                    let (dx, dy) = (i32::from(p.x) - hx, i32::from(p.y) * 2 - hy);
                    let (along, off) = match way {
                        Way::Left => (-dx, dy.abs()),
                        Way::Right => (dx, dy.abs()),
                        Way::Up => (-dy, dx.abs()),
                        Way::Down => (dy, dx.abs()),
                    };
                    (along > 0 && (!cone || off < along)).then_some((along + 2 * off, i))
                })
                .min()
                .map(|(_, i)| i)
        };
        pick(true).or_else(|| if matches!(way, Way::Up | Way::Down) { pick(false) } else { None })
    }

    /// A circle just made, `index`, put where the screen showed the add
    /// circle, `spot` — on a canvas; in the grid it takes the next cell.
    pub fn place_new(&mut self, index: usize, spot: Place) {
        if let Some(slot) = self.slots.get_mut(index).filter(|s| s.at.is_some()) {
            slot.at = Some(spot);
        }
    }

    /// Every circle given a place of its own when any has one: what a
    /// session's file makes sure of, a circle it left without one landing
    /// in the first free place.
    pub(super) fn settle_places(&mut self) {
        if !self.pinned() {
            return;
        }
        for i in 0..self.slots.len() {
            if self.slots[i].at.is_none() {
                self.slots[i].at = Some(self.spare(Grid::default(), i.saturating_sub(1)));
            }
        }
    }
}
