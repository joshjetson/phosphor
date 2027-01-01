//! A Dream layer's own rack, the screen-free half: which layer's effects
//! and sends the track's rack is on, and the clip view's place kept while
//! it is.
//!
//! A layer's chain is edited with the very rack, panels, faces, keys and
//! effects browser a track's chain is — nothing is drawn or turned twice —
//! as a playground circle's is (see `crate::playground::fx_panel`). While
//! a layer has the rack, every door the effect layer reads its chain
//! through ([`NavState::fx_chain_here`]) answers with the layer's, and the
//! rack's rows are the layer's effects, then its sends, a row a return.
//! Esc from the rack gives the clip view back as the player left it: the
//! layer table, the cursor on the `fx` cell.

use crate::state::{ClipTab, ClipViewFocus, FxInstance, FxPanelTab, FxView, NavState, Pane, RackSlot};

use super::Layer;

/// The layer that has the rack, and the clip view's place before it did.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerRack {
    /// The Dream track, by its row, and the layer on it.
    pub track: usize,
    pub layer: usize,
    kept: (FxView, usize, ClipTab, ClipViewFocus, FxPanelTab),
}

impl NavState {
    /// The Dream track and layer whose rack the effect layer is on, while
    /// that layer is still there and its track still has the cursor.
    #[must_use]
    pub fn layer_rack(&self) -> Option<(usize, usize)> {
        let rack = self.dream.rack.as_ref()?;
        let layers = self.tracks.get(rack.track)?.dream_track()?.patch.as_ref()?.layers.len();
        (self.track_cursor == rack.track && rack.layer < layers).then_some((rack.track, rack.layer))
    }

    /// That layer.
    #[must_use]
    pub fn rack_layer(&self) -> Option<&Layer> {
        let (track, layer) = self.layer_rack()?;
        self.tracks.get(track)?.dream_track()?.patch.as_ref()?.layers.get(layer)
    }

    /// Its effects, for [`NavState::fx_chain_here`].
    #[must_use]
    pub fn rack_layer_fx(&self) -> Option<&[FxInstance]> {
        self.rack_layer().map(|l| l.fx.as_slice())
    }

    /// Whether the effect layer is on a chain that is not a strip's: a
    /// playground circle's or a Dream layer's. Such a chain has no MIDI
    /// rack, no LFOs, no sidechain keys, and copies no whole chain.
    #[must_use]
    pub fn chain_borrowed(&self) -> bool {
        self.loop_fx().is_some() || self.layer_rack().is_some()
    }

    /// Layer `layer` of track `track` takes the rack: the clip view's place
    /// kept, the rack's cursor on its first row.
    pub fn take_layer_rack(&mut self, track: usize, layer: usize) {
        self.drop_layer_rack();
        let view = &mut self.clip_view;
        let kept = (std::mem::take(&mut view.fx), view.fx_cursor, view.clip_tab, view.focus, view.fx_panel_tab);
        self.dream.rack = Some(LayerRack { track, layer, kept });
        view.fx_cursor = 0;
        view.clip_tab = ClipTab::Fx;
        view.focus = ClipViewFocus::FxPanel;
        view.fx_panel_tab = FxPanelTab::TrackFx;
        self.focused_pane = Pane::ClipView;
        self.fx_menu.open = false;
    }

    /// The layer lets go of the rack: the clip view back where it was.
    pub fn drop_layer_rack(&mut self) {
        let Some(rack) = self.dream.rack.take() else { return };
        let view = &mut self.clip_view;
        (view.fx, view.fx_cursor, view.clip_tab, view.focus, view.fx_panel_tab) = rack.kept;
        self.fx_menu.open = false;
    }

    /// Once a frame, and after an undo: a rack whose layer has gone — the
    /// cursor moved to another track, the layer deleted or undone away —
    /// lets go; one still there keeps its cursor and its open effect on
    /// slots that exist.
    pub fn follow_layer_rack(&mut self) {
        if self.dream.rack.is_none() {
            return;
        }
        if self.layer_rack().is_none() {
            return self.drop_layer_rack();
        }
        // The player went to another tab of the clip view: the rack is let
        // go where they are, nothing put back over where they went.
        if self.clip_view.clip_tab != ClipTab::Fx {
            self.dream.rack = None;
            return;
        }
        let len = self.rack_len();
        let effects = self.fx_chain_here().len();
        self.clip_view.fx_cursor = self.clip_view.fx_cursor.min(len.saturating_sub(1));
        if self.clip_view.fx.slot.is_some_and(|open| open >= effects) {
            self.clip_view.fx.close();
            self.clip_view.focus = ClipViewFocus::FxPanel;
        }
    }

    /// The rack's rows on a layer: its effects, then a send a return.
    pub(crate) fn layer_rack_len(&self, layer: &Layer) -> usize {
        layer.fx.len() + self.returns().count()
    }

    /// What row `cursor` of a layer's rack is.
    pub(crate) fn layer_rack_slot(&self, layer: &Layer, cursor: usize) -> Option<RackSlot> {
        match cursor.checked_sub(layer.fx.len()) {
            None => Some(RackSlot::Audio(cursor)),
            Some(place) => self.return_at_place(place).map(RackSlot::Send),
        }
    }
}
