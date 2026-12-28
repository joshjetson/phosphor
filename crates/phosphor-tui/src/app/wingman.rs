//! App methods: the wingman — the reading it takes before each frame, its
//! source chosen and stepped, and its words. What it lights and why lives
//! in `phosphor_app::wingman`; this is the keys and the messages.

use super::*;
use crate::state::{MidiFxInstance, MidiFxType};
use phosphor_app::wingman::{sources, Source};

impl App {
    /// Before each frame: the wingman reads the roll's track and its
    /// source at the playhead. Held aside for the read, as motion is.
    pub(crate) fn follow_wingman(&mut self, snap: &phosphor_core::transport::TransportSnapshot) {
        let mut wingman = std::mem::take(&mut self.nav.wingman);
        wingman.follow(&self.nav, snap, self.engine.config.sample_rate);
        self.nav.wingman = wingman;
    }

    /// A wingman about to land on `tracks[track_index]`: pointed at the
    /// track it should light there — the one it was copied pointing at,
    /// unless that is this track or cannot be lit from here, else the
    /// nearest track with notes.
    pub(crate) fn aim_wingman(&self, track_index: usize, instance: &mut MidiFxInstance) {
        if instance.fx_type != MidiFxType::Wingman {
            return;
        }
        let tracks = &self.nav.tracks;
        let keeps = instance.source.as_ref().and_then(|s| sources::find(tracks, s)).is_some_and(|i| {
            tracks.get(track_index).is_some_and(|dest| sources::refusal(dest, &tracks[i]).is_none())
        });
        if !keeps {
            instance.source = sources::first_choice(tracks, track_index).and_then(|i| sources::source_of(tracks, i));
        }
    }

    /// What a wingman says as it lands, or when it is switched on.
    pub(crate) fn wingman_words(&self, track_index: usize) -> String {
        match self.nav.tracks.get(track_index).and_then(sources::of_track) {
            Some(source) => format!("wingman \u{2192} {} \u{00b7} lights its keys here", self.source_label(source)),
            None => "wingman \u{00b7} no track to follow \u{00b7} h/l picks one".to_string(),
        }
    }

    /// A source as the panel and the messages name it: the track's name
    /// now, or the name it had and `(missing)` once it is gone.
    pub(crate) fn source_label(&self, source: &Source) -> String {
        match sources::find(&self.nav.tracks, source) {
            Some(i) => self.nav.tracks[i].name.clone(),
            None => format!("{} (missing)", source.name),
        }
    }

    /// `h`/`l` on the wingman's panel: the next track it can light, as one
    /// undo step. Says why when there is none to step to.
    pub(crate) fn step_wingman_source(&mut self, slot: usize, delta: i32) {
        let track_idx = self.nav.track_cursor;
        let Some(instance) = self.nav.tracks.get(track_idx).and_then(|t| t.midi_fx.get(slot)) else { return };
        if instance.fx_type != MidiFxType::Wingman {
            return;
        }
        let current = instance.source.as_ref().map(|s| s.id);
        let Some(next) = sources::stepped(&self.nav.tracks, track_idx, current, delta) else {
            return self.flash("no other instrument track to follow");
        };
        let source = sources::source_of(&self.nav.tracks, next);
        let before = self.nav.undo_checkpoint(crate::state::undo::UndoScope::TrackMidiFx { track_idx });
        if let Some(instance) = self.nav.tracks.get_mut(track_idx).and_then(|t| t.midi_fx.get_mut(slot)) {
            instance.source = source;
        }
        self.nav.commit_undo(before, "wingman source");
        let words = self.wingman_words(track_idx);
        self.flash(words);
    }

    /// One key on the wingman's panel: `h`/`l` pick the source; `m` and
    /// `b` switch the lights; Esc goes back.
    pub(crate) fn handle_wingman_panel_keys(&mut self, key: crossterm::event::KeyEvent, slot: usize) {
        match key.code {
            KeyCode::Char('h' | 'H') | KeyCode::Left => self.step_wingman_source(slot, -1),
            KeyCode::Char('l' | 'L') | KeyCode::Right => self.step_wingman_source(slot, 1),
            KeyCode::Char('b' | 'm') => self.toggle_midi_fx_bypass(slot),
            KeyCode::Esc | KeyCode::Char('q') => self.close_fx_panel(),
            _ => {}
        }
    }
}
