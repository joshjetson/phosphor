//! App methods: the automation lanes' road to the engine — the once-a-frame
//! follow, and a captured set of lanes put back. See
//! `phosphor_app::envelope`.

use super::*;

impl App {
    /// Before each frame: overrides seen, and every track whose lanes
    /// changed told them (see `phosphor_app::envelope::follow`).
    pub(crate) fn follow_automation(&mut self) {
        let lent = self.nav.sampler_source.as_deref().map(|mode| mode.track_idx);
        let commands = self.nav.automation.follow.follow(&self.nav.tracks, lent);
        for command in commands {
            let _ = self.engine.shared.mixer_command_tx.send(command);
        }
    }

    /// The engine track behind row `track_idx` holds lanes other than the
    /// follow last sent — a build, an instrument put in its slot — so they
    /// are sent again now, after whatever the build queued.
    pub(crate) fn resend_automation(&mut self, track_idx: usize) {
        if let Some(id) = self.nav.tracks.get(track_idx).and_then(|t| t.mixer_id) {
            self.nav.automation.follow.resend(id);
            self.follow_automation();
        }
    }

    /// A captured set of lanes put back on a track: an undo, a redo, a
    /// chain pasted. The follow tells the engine.
    pub(crate) fn apply_lanes_slice(&mut self, track_idx: usize, lanes: &phosphor_app::envelope::Lanes) {
        if let Some(track) = self.nav.tracks.get_mut(track_idx) {
            track.automation = lanes.clone();
        }
        // A held point's place may be another point's now.
        self.nav.automation.held = None;
        self.follow_automation();
    }
}
