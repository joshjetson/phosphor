//! The playground's fx panel, the screen-free half: which circle's chain
//! the effect panels are on, and the clip view's panel state they borrow
//! while it is.
//!
//! A circle's chain is edited with the very rack, panels, faces, keys and
//! clicks a track's chain is — nothing is drawn or turned twice. Those
//! read where the clip view stands: the open effect, the knob under its
//! cursor, the rack's cursor, which half has the keys. So while the fx
//! panel has the keys it *borrows* those fields: the track's are kept here
//! and the circle's put in their place, and both go back the moment the
//! panel lets go — a track's open effect is just as it was when the
//! player comes back to it. And every door the effect layer reads its
//! chain through (see [`NavState::fx_chain_here`]) answers with the
//! circle's while one is borrowed.

use crate::state::{ClipTab, ClipViewFocus, FxInstance, FxPanelTab, FxView, NavState, Pane};

/// The clip view's fields the effect layer stands on.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    fx: FxView,
    fx_cursor: usize,
    clip_tab: ClipTab,
    focus: ClipViewFocus,
    fx_panel_tab: FxPanelTab,
    pane: Pane,
}

impl Place {
    /// A circle's panel as it opens: its rack has the keys, no effect open.
    fn rack() -> Self {
        Self {
            fx: FxView::default(),
            fx_cursor: 0,
            clip_tab: ClipTab::Fx,
            focus: ClipViewFocus::FxPanel,
            fx_panel_tab: FxPanelTab::TrackFx,
            pane: Pane::ClipView,
        }
    }
}

#[derive(Debug)]
pub struct FxPanel {
    /// The circle whose chain has the keys, by id, while the panel has
    /// them.
    circle: Option<u16>,
    /// The circle the panel last had, by id: whose place `kept` holds
    /// between times.
    last: Option<u16>,
    /// The track's place while the panel has the keys; the circle's
    /// between times.
    kept: Place,
    /// The effect `y` copied off a circle's chain, for `p`.
    pub clipboard: Option<FxInstance>,
}

impl Default for FxPanel {
    fn default() -> Self {
        Self { circle: None, last: None, kept: Place::rack(), clipboard: None }
    }
}

impl FxPanel {
    /// The circle whose chain has the keys, by id.
    #[must_use]
    pub fn circle(&self) -> Option<u16> {
        self.circle
    }
}

impl NavState {
    /// Swap the clip view's effect fields with the ones kept.
    fn swap_place(&mut self) {
        let kept = &mut self.playground_screen.fx.kept;
        let view = &mut self.clip_view;
        std::mem::swap(&mut view.fx, &mut kept.fx);
        std::mem::swap(&mut view.fx_cursor, &mut kept.fx_cursor);
        std::mem::swap(&mut view.clip_tab, &mut kept.clip_tab);
        std::mem::swap(&mut view.focus, &mut kept.focus);
        std::mem::swap(&mut view.fx_panel_tab, &mut kept.fx_panel_tab);
        std::mem::swap(&mut self.focused_pane, &mut kept.pane);
        // The add menu is the place's too: one left up goes.
        self.fx_menu.open = false;
    }

    /// The fx panel takes the keys, on circle `id`'s chain: where the
    /// player left it on that circle, or at its rack on another.
    pub fn take_loop_fx(&mut self, id: u16) {
        if self.playground_screen.fx.circle.is_some() {
            return self.point_loop_fx(id);
        }
        if self.playground_screen.fx.last != Some(id) {
            self.playground_screen.fx.kept = Place::rack();
        }
        self.swap_place();
        self.playground_screen.fx.circle = Some(id);
        self.playground_screen.fx.last = Some(id);
        // Its chain may have changed since — an undo, a paste.
        self.hold_loop_fx();
    }

    /// The fx panel's place held to its circle's chain as it is now: the
    /// rack's cursor on a slot there, an effect open only if it is still
    /// there — after an undo took one away, or put a shorter chain back.
    pub fn hold_loop_fx(&mut self) {
        if self.playground_screen.fx.circle.is_none() {
            return;
        }
        let len = self.fx_chain_here().len();
        self.clip_view.fx_cursor = self.clip_view.fx_cursor.min(len.saturating_sub(1));
        if self.clip_view.fx.slot.is_some_and(|open| open >= len) {
            self.clip_view.fx.close();
            self.clip_view.focus = ClipViewFocus::FxPanel;
        }
    }

    /// The fx panel, with the keys, on circle `id`'s chain instead: at its
    /// rack, no effect open — another circle's slots are another chain.
    pub fn point_loop_fx(&mut self, id: u16) {
        let panel = &mut self.playground_screen.fx;
        if panel.circle.is_none() || panel.circle == Some(id) {
            return;
        }
        panel.circle = Some(id);
        panel.last = Some(id);
        let rack = Place::rack();
        self.clip_view.fx = rack.fx;
        self.clip_view.fx_cursor = rack.fx_cursor;
        self.clip_view.clip_tab = rack.clip_tab;
        self.clip_view.focus = rack.focus;
        self.fx_menu.open = false;
    }

    /// The fx panel lets go of the keys: the clip view's own place back.
    pub fn drop_loop_fx(&mut self) {
        if self.playground_screen.fx.circle.take().is_some() {
            self.swap_place();
        }
    }

    /// Once a frame: the fx panel, while it has the keys, stays on the
    /// active circle — a click or a launch may have moved it — and lets go
    /// with no circle active, or with the screen gone.
    pub fn follow_loop_fx(&mut self) {
        if self.playground_screen.fx.circle.is_none() {
            return;
        }
        let count = self.playground.slots.len();
        let active = self.playground_screen.active(count).map(|i| self.playground.slots[i].id);
        match active.filter(|_| self.playground_screen.open) {
            Some(id) => self.point_loop_fx(id),
            None => self.drop_loop_fx(),
        }
    }

    /// A song closing or opening: the fx panel lets go, and forgets the
    /// circle it last had and its place there — the next song's circles
    /// are strangers that may carry the same ids. What `y` copied stays,
    /// as every clipboard does.
    pub fn forget_loop_fx(&mut self) {
        self.drop_loop_fx();
        let clipboard = self.playground_screen.fx.clipboard.take();
        self.playground_screen.fx = FxPanel { clipboard, ..FxPanel::default() };
    }

    /// Off the playground, whichever way: the fx panel lets go first, so
    /// the pane the player goes to is the one that is focused.
    pub fn leave_playground(&mut self) {
        self.drop_loop_fx();
        self.playground_screen.close();
    }

    /// The circle the effect panels are on: the fx panel's, while it has
    /// the keys.
    #[must_use]
    pub fn loop_fx(&self) -> Option<&super::Slot> {
        self.playground.slot(self.playground_screen.fx.circle?)
    }

    /// Its place among the circles.
    #[must_use]
    pub fn loop_fx_index(&self) -> Option<usize> {
        self.playground.index_of(self.playground_screen.fx.circle?)
    }

    /// The chain the effect layer is on: the fx panel's circle's while it
    /// has the keys, a Dream layer's while it has the rack (see
    /// `crate::dream::rack`), else the cursor track's.
    #[must_use]
    pub fn fx_chain_here(&self) -> &[FxInstance] {
        if self.playground_screen.fx.circle.is_some() {
            return self.loop_fx().map_or(&[], |s| s.fx.as_slice());
        }
        if let Some(chain) = self.rack_layer_fx() {
            return chain;
        }
        self.current_track().map_or(&[], |t| t.fx_chain.as_slice())
    }
}
