//! App methods: the playground's canvas — a circle carried to a new place
//! by its keys (`v`, `-- MOVE --`) or by the pointer, a link drawn as a
//! wire from a circle's port to another, and the canvas scrolled.
//!
//! Both hands carry a circle the same way: it is held as a move (the
//! app's one held edit), moved by `PlaygroundState::move_circle`, and put
//! down by `PlaygroundState::land` — off any circle it covers, to the
//! nearest free place, shown as an empty ring while it is carried. The
//! whole carry is one undo step; Esc puts it back where it was. A wire
//! drawn from a port links through `link_circles`, as `L` does.

use crossterm::event::MouseEvent;

use super::mouse_drag::Grab;
use super::*;
use crate::ui::hit::{Spot, Target};
use crate::ui::playground::Shape;
use phosphor_app::playground::canvas::Place;
use phosphor_app::playground::screen::Holding;

/// Cells the pointer must go from a name's press before the circle is
/// carried: a click's wobble moves nothing.
const DEAD_ZONE: u16 = 2;

impl App {
    // ── By the keys ──

    /// `v`, the move tool's letter: circle `index` held to be carried.
    pub(crate) fn hold_circle_place(&mut self, index: usize) {
        self.hold(index, Holding::Move);
        let name = self.circle_name(index);
        self.flash(format!("moving {name} \u{b7} enter puts down"));
    }

    /// The carried circle moved `dx` units across and `dy` down, the canvas
    /// scrolled to keep it in sight.
    pub(crate) fn carry_held_circle(&mut self, dx: i32, dy: i32) {
        let Some(index) = self.carried() else { return };
        let to = self.circle_place(index).moved(dx, dy);
        self.move_circle_to(index, to);
        self.nav.playground_screen.bring_into_view(to);
    }

    /// Enter, a button let go — or Esc, `keep` false: the carried circle
    /// put down where it is, off any circle it covers, as one undo step;
    /// or back where it was.
    pub(crate) fn put_circle_down(&mut self, keep: bool) {
        let Some(index) = self.carried() else { return };
        let name = self.circle_name(index);
        if !keep {
            self.settle_held(false);
            return self.flash(format!("{name} is back where it was"));
        }
        let was = self.nav.playground.slots.get(index).and_then(|s| s.at);
        let at = self.nav.playground.landing(index);
        // Kept as one step, landing as it goes — see `drop_held_edit`.
        self.settle_held(true);
        if let Some(at) = at {
            self.nav.playground_screen.bring_into_view(at);
        }
        if at == was {
            self.flash(format!("{name} put down \u{b7} u undoes"));
        } else {
            self.flash(format!("{name} moved off another \u{b7} u undoes"));
        }
    }

    /// Where a circle `a` adds or `p` pastes lands: where the add circle
    /// is drawn, beside the circle the cursor was last on.
    pub(super) fn new_circle_spot(&self) -> Place {
        let screen = &self.nav.playground_screen;
        self.nav.playground.spare(screen.view.grid, screen.anchor)
    }

    /// The circle being carried.
    fn carried(&self) -> Option<usize> {
        self.held_index(|h| h.what == Holding::Move)
    }

    /// Where circle `index` stands now.
    fn circle_place(&self, index: usize) -> Place {
        let view = &self.nav.playground_screen.view;
        self.nav.playground.place(index, view.grid, self.nav.playground_screen.anchor)
    }

    /// Circle `index` moved to `to`: inside the held move, whose undo step
    /// it is part of.
    fn move_circle_to(&mut self, index: usize, to: Place) {
        let grid = self.nav.playground_screen.view.grid;
        self.play_playground(|pg, _, _| pg.move_circle(index, to, grid));
    }

    // ── By the pointer ──

    /// The canvas as the last frame drew it: what the pointer's cells are
    /// read against.
    fn canvas_shape(&self) -> Option<Shape> {
        let room = self.mouse.hits.find(Target::Playground(Spot::Canvas))?;
        Some(Shape::laid(room, self.nav.playground_screen.view))
    }

    /// A press on circle `index`'s name, its handle: the circle picked at
    /// once, as a click on the name always did, and taken hold of — where
    /// on it the pointer is kept — for a carry once the pointer is well
    /// away.
    pub(super) fn press_circle(&mut self, target: Target, event: &MouseEvent, index: usize) {
        self.click_playground(Spot::Name(index), false);
        let at = self.circle_place(index);
        let pointer = self.canvas_shape().map_or(at, |s| s.place_at((i32::from(event.column), i32::from(event.row))));
        let by = (i64::from(pointer.x) - i64::from(at.x), i64::from(pointer.y) - i64::from(at.y));
        self.take_hold(target, event, by);
    }

    /// The pointer moved with circle `index` held by its name: carried to
    /// it, and the canvas scrolled a unit when the pointer is at its edge,
    /// so a circle can be taken past what the screen shows. A hand's
    /// wobble carries nothing: the carry starts only once the pointer is
    /// [`DEAD_ZONE`] cells from the press and in another unit.
    pub(super) fn drag_circle(&mut self, grab: &Grab, index: usize) {
        let Some(shape) = self.canvas_shape() else { return };
        let (x, y) = grab.at;
        let offset = (-(grab.origin.0 as i32), -(grab.origin.1 as i32));
        if self.carried() != Some(index) {
            let away = grab.at.0.abs_diff(grab.pressed.0).max(grab.at.1.abs_diff(grab.pressed.1));
            let to = shape.place_at((i32::from(x), i32::from(y))).moved(offset.0, offset.1);
            if away < DEAD_ZONE || to == self.circle_place(index) {
                return;
            }
            // An edit held on another circle is kept, as Enter keeps it.
            self.settle_held(true);
            self.nav.playground_screen.adding = None;
            self.point_at_circle(index);
            self.hold(index, Holding::Move);
        }
        let room = shape.grid;
        let dx = if x <= room.x { -1 } else { i32::from(x + 1 >= room.right()) };
        let dy = if y <= room.y { -1 } else { i32::from(y + 1 >= room.bottom()) };
        let view = &mut self.nav.playground_screen.view;
        view.pan = view.pan.moved(dx, dy);
        let shape = Shape::laid(room, *view);
        let to = shape.place_at((i32::from(x), i32::from(y))).moved(offset.0, offset.1);
        self.move_circle_to(index, to);
    }

    /// The button up on what a press on the canvas held — or Esc, `keep`
    /// false.
    pub(super) fn put_down_on_canvas(&mut self, grab: &Grab, keep: bool) {
        match grab.target {
            Target::Playground(Spot::Name(index)) => self.put_down_circle(index, keep),
            Target::Playground(Spot::Port(index)) => self.put_down_port(grab, index, keep),
            _ => {}
        }
    }

    /// The button up over circle `index`'s name, held since its press — or
    /// Esc, `keep` false: a carry put down, or put back. A press that never
    /// carried it picked it already.
    fn put_down_circle(&mut self, index: usize, keep: bool) {
        if self.carried() == Some(index) {
            self.put_circle_down(keep);
        }
    }

    /// The pointer moved with circle `index`'s port held: a wire drawn from
    /// it to the pointer.
    pub(super) fn drag_port(&mut self, grab: &Grab, index: usize) {
        self.nav.playground_screen.adding = None;
        self.nav.playground_screen.wiring = Some((index, grab.at));
    }

    /// The button up with a wire drawn from circle `index`'s port: over
    /// another circle it links them, as `L` does; anywhere else, nothing.
    /// A press on the port that never moved is `L` itself.
    fn put_down_port(&mut self, grab: &Grab, index: usize, keep: bool) {
        self.nav.playground_screen.wiring = None;
        if !keep {
            return;
        }
        if !grab.travelled {
            self.point_at_circle(index);
            return self.start_link(index);
        }
        let under = self.mouse.hits.at(grab.at.0, grab.at.1).map(|(_, target)| target);
        match under {
            Some(Target::Playground(Spot::Circle(to) | Spot::Name(to) | Spot::Port(to))) if to != index => {
                self.link_circles(index, to);
            }
            _ => self.flash("no link made \u{b7} let go on a circle"),
        }
    }

    /// The wheel over the canvas: scrolled a circle's room down or up —
    /// across, `sideways` — held to the circles.
    pub(super) fn scroll_canvas(&mut self, down: bool, sideways: bool) {
        let step = if down { 1 } else { -1 };
        let (dx, dy) = if sideways { (step, 0) } else { (0, step) };
        let screen = &self.nav.playground_screen;
        let extent = self.nav.playground.extent(screen.view.grid, screen.anchor);
        self.nav.playground_screen.scroll(dx, dy, extent);
    }
}
