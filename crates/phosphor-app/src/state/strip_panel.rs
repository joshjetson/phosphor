//! The clip view of a strip with no clips: a return, the master, a group.
//!
//! The same room a track's effects live in — the `[trk fx]` rack on the
//! left, the open effect's panel or face on the right — so every strip's
//! chain is seen, turned, bypassed, reordered and removed by the one rack
//! and its keys, mouse, undo and LFOs. What such a strip lacks is the
//! instrument's half: no `[synth]` column, no roll, no `[inst]`. In their
//! place the right side has the strip's own page (`ClipTab::Strip`).

use super::{ClipTab, ClipViewFocus, FxPanelTab, NavState, TrackState};

impl NavState {
    /// Whether the clip view is showing a strip with no clips: the cursor
    /// is on a return, the master or a group (and the playground's circle
    /// does not have the panel).
    #[must_use]
    pub fn strip_view(&self) -> bool {
        self.loop_fx().is_none() && self.current_track().is_some_and(is_strip)
    }

    /// Whether the master's clip view is up — its rack, an effect's panel
    /// or its own page — and not the scope in its place: the time the
    /// page's loudness is measured, so a trip into the EQ's panel and back
    /// does not start the integrated reading over.
    #[must_use]
    pub fn master_view_up(&self) -> bool {
        // The mixer's master strip reads the loudness too.
        !self.scope_open() && (self.master_clip_view() || self.mixer.open)
    }

    /// Whether the clip view is the master's.
    fn master_clip_view(&self) -> bool {
        self.clip_view_visible && self.strip_view() && self.current_track().is_some_and(TrackState::is_master)
    }

    /// Whether the master's own page — its meters and loudness — is the
    /// one showing.
    #[must_use]
    pub fn master_page_shown(&self) -> bool {
        !self.scope_open() && self.master_clip_view() && self.clip_view.clip_tab == ClipTab::Strip
    }

    /// Open the clip view onto the cursor strip's rack, its own page beside
    /// it. Any effect panel left open is another strip's, and goes.
    pub fn open_strip_panel(&mut self) {
        self.clip_view_visible = true;
        self.clip_view_target = None;
        self.clip_view.fx.close();
        self.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        self.clip_view.focus = ClipViewFocus::FxPanel;
        self.clip_view.clip_tab = ClipTab::Strip;
        self.clip_view.fx_cursor = 0;
    }

    /// The add-effect menu, from the top, for the strip under the cursor:
    /// its MIDI effects listed only where there are notes for them (see
    /// [`TrackState::takes_midi_fx`]). A circle's menu lists them, and
    /// says why not when one is chosen.
    pub fn open_fx_menu(&mut self) {
        let midi = self.loop_fx().is_some() || self.current_track().is_none_or(TrackState::takes_midi_fx);
        self.fx_menu.open_at_top();
        self.fx_menu.midi = midi;
    }

    /// `Enter` on a strip's `fx` cell: its rack, with the keys, and the
    /// add menu over it when there is nothing in it yet.
    pub fn open_rack_here(&mut self) {
        if self.strip_view() {
            self.open_strip_panel();
        } else if !self.clip_view_visible {
            self.show_current_track_controls();
        }
        self.clip_view_visible = true;
        self.clip_view.fx_panel_tab = FxPanelTab::TrackFx;
        self.clip_view.focus = ClipViewFocus::FxPanel;
        self.focus_pane(super::Pane::ClipView);
        if self.rack_len() == 0 {
            self.open_fx_menu();
        }
    }

    /// What the strip page's tab is called: `[master]`, `[return]`,
    /// `[group]`.
    #[must_use]
    pub fn strip_tab_label(&self) -> &'static str {
        match self.current_track() {
            Some(t) if t.is_master() => "master",
            Some(t) if t.is_group() => "group",
            _ => "return",
        }
    }
}

/// Whether `track` is a strip with no clips of its own.
#[must_use]
pub fn is_strip(track: &TrackState) -> bool {
    track.is_bus() || track.is_group()
}
