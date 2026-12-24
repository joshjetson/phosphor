//! The playground screen's own state: whether it is up, where its cursor
//! is, the add list and the clipboard. The screen's, not the song's — it
//! is never saved, and a song opened leaves it as it was.

use super::add::AddRow;
use super::canvas::{Grid, Place, Way, PITCH};
use super::{PlaygroundState, Slot};

/// Where the keys are on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    /// The circles: h/j/k/l walk them.
    #[default]
    Grid,
    /// The mixer strip under them: h/l move the crossfader.
    Mixer,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub open: bool,
    pub focus: Focus,
    /// The circle under the cursor. One past the last is the add circle.
    pub cursor: usize,
    /// The last circle the cursor was on, not the add circle: where a new
    /// one lands beside. See [`super::canvas`].
    pub anchor: usize,
    /// How the canvas is laid on the screen: set before every key and
    /// frame, as the track pane's rows are.
    pub view: View,
    /// A wire being drawn by the pointer from circle `.0`'s port, its end
    /// at the screen's cell `.1`.
    pub wiring: Option<(usize, (u16, u16))>,
    /// The add list while it is up: its rows, and the row under its cursor.
    pub adding: Option<(Vec<AddRow>, usize)>,
    /// The circle `y` copied, for `p`.
    pub clipboard: Option<Slot>,
    /// The circle a question or a name prompt is about, by its id — taken
    /// when it is asked, so the answer lands on that circle whatever the
    /// cursor or the circles have done meanwhile.
    pub asked: Option<u16>,
    /// `L`: a link being made from this circle, the cursor walking to the
    /// one it will lead into.
    pub linking: Option<usize>,
    /// A circle held for an edit made of many presses — its link's
    /// transition (`t`) or its downbeat (`g`). The circles as they were
    /// are the app's held edit, for Esc to put back and Enter to make one
    /// undo step of.
    pub held: Option<Held>,
    /// How long the set being recorded has run, in seconds, while one is:
    /// the screen's copy of the recorder's, set once a frame.
    pub recording: Option<f64>,
    /// The fx panel: the active circle's chain. See [`super::fx_panel`].
    pub fx: super::fx_panel::FxPanel,
}

/// An edit held open on one circle.
#[derive(Debug)]
pub struct Held {
    pub index: usize,
    pub what: Holding,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Holding {
    /// Its link's transition.
    Link,
    /// Its downbeat, with the start of its recording drawn as a strip of
    /// peaks over this many seconds.
    Downbeat { peaks: Vec<f32>, seconds: f64 },
    /// Its place on the canvas, carried by h/j/k/l or the pointer: drawn
    /// over the rest, the place it would land on shown when that is
    /// elsewhere.
    Move,
}

/// How the canvas is laid on the screen, as the screen's size and the
/// circles' size lay it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct View {
    /// How circles with no place of their own stand.
    pub grid: Grid,
    /// The canvas's units the screen shows across and down.
    pub size: Place,
    /// The first of them, across and down: where it is scrolled to.
    pub pan: Place,
    /// The circles' size, and what it was chosen for — the screen's size
    /// and how many circles — so a move never changes it: only a new
    /// screen size, a circle added or deleted, or a song opened does.
    pub zoom: Option<(usize, (u16, u16, usize))>,
    /// The cells a grid of circles never moved is drawn off its units,
    /// across and down: what rounding its centring to whole units lost, so
    /// it stands exactly where it always did.
    pub nudge: (i16, i16),
    /// The cursor the canvas was last scrolled to: a frame scrolls to a
    /// cursor moved since, and leaves the wheel's scroll alone otherwise.
    pub followed: Option<usize>,
}

impl Screen {
    pub fn show(&mut self) {
        self.open = true;
        self.focus = Focus::Grid;
        self.adding = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.adding = None;
        self.linking = None;
        self.wiring = None;
    }

    /// Move the cursor to the nearest circle the way `way` goes (see
    /// [`PlaygroundState::nearest`]). Down with nothing below goes onto
    /// the mixer strip, and up from there comes back.
    pub fn step(&mut self, way: Way, pg: &PlaygroundState) {
        match self.focus {
            Focus::Mixer if way == Way::Up => self.focus = Focus::Grid,
            Focus::Mixer => {}
            Focus::Grid => match pg.nearest(self.cursor.min(pg.slots.len()), way, self.view.grid, self.anchor) {
                Some(index) => self.cursor = index,
                None if way == Way::Down => self.focus = Focus::Mixer,
                None => {}
            },
        }
        self.keep_in_view(pg);
    }

    /// The cursor kept on a circle that exists, and the canvas scrolled to
    /// show it.
    pub fn keep_in_view(&mut self, pg: &PlaygroundState) {
        let count = pg.slots.len();
        self.cursor = self.cursor.min(count);
        if self.cursor < count {
            self.anchor = self.cursor;
        }
        self.anchor = self.anchor.min(count.saturating_sub(1));
        self.bring_into_view(pg.place(self.cursor, self.view.grid, self.anchor));
        self.view.followed = Some(self.cursor);
    }

    /// A frame's layout: `view` as the screen lays the canvas out now —
    /// its scroll kept, moved only to a cursor moved since the last frame
    /// or to a new circle size, and held to the canvas.
    pub fn lay(&mut self, view: View, pg: &PlaygroundState) {
        let followed = if self.view.zoom == view.zoom { self.view.followed } else { None };
        self.view = View { pan: self.view.pan, followed, ..view };
        if followed != Some(self.cursor) {
            self.keep_in_view(pg);
        }
        self.hold_scroll(pg.extent(self.view.grid, self.anchor));
    }

    /// The canvas scrolled, as little as it takes, to show a circle at
    /// `at` whole — its top left, on a screen too small for all of it.
    pub fn bring_into_view(&mut self, at: Place) {
        let fit = |pan: &mut u16, at: u16, pitch: u16, size: u16| {
            *pan = (*pan).max((at + pitch).saturating_sub(size)).min(at);
        };
        let view = &mut self.view;
        fit(&mut view.pan.x, at.x, PITCH.x, view.size.x);
        fit(&mut view.pan.y, at.y, PITCH.y, view.size.y);
    }

    /// The canvas scrolled `dx` circles across and `dy` down — the wheel —
    /// held to the canvas's `extent`.
    pub fn scroll(&mut self, dx: i32, dy: i32, extent: Place) {
        let pan = self.view.pan.moved(dx * i32::from(PITCH.x), dy * i32::from(PITCH.y));
        self.view.pan = pan;
        self.hold_scroll(extent);
    }

    /// The scroll held to the canvas's `extent`: never past its last
    /// screenful.
    pub fn hold_scroll(&mut self, extent: Place) {
        let view = &mut self.view;
        view.pan.x = view.pan.x.min(extent.x.saturating_sub(view.size.x));
        view.pan.y = view.pan.y.min(extent.y.saturating_sub(view.size.y));
    }

    /// The active circle: the one the cursor stands on — last picked,
    /// clicked or launched — when it is on one rather than on the add
    /// circle. Its effects are the fx panel's.
    #[must_use]
    pub fn active(&self, count: usize) -> Option<usize> {
        (self.cursor < count).then_some(self.cursor)
    }

    /// The add list's cursor moved `delta` rows, held to its rows.
    pub fn step_add(&mut self, delta: i32) {
        if let Some((rows, at)) = self.adding.as_mut() {
            *at = at.saturating_add_signed(delta as isize).min(rows.len().saturating_sub(1));
        }
    }
}
