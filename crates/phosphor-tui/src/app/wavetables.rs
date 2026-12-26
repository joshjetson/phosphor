//! App methods: keeping each wavetable synth's engine in step with its
//! track — the tables its panel names and the tap its modulation is
//! published into. What was given, and what to send, is
//! [`phosphor_app::wavetable::engines`]'s; this only sends it.

use super::*;

impl App {
    /// Send each wavetable engine what its track's panel names and it was
    /// not last given — see `phosphor_app::wavetable::engines`.
    pub(crate) fn reconcile_wavetables(&mut self) {
        let mut out = Vec::new();
        self.nav.wavetable_engines.reconcile(&self.nav.tracks, &mut out);
        for command in out {
            let _ = self.engine.shared.mixer_command_tx.send(command);
        }
    }

    /// A track's engine has just been built and handed its tables whole
    /// (`engine_build::body`), so the reconcile pass is told so rather than
    /// sending them again.
    pub(crate) fn note_tables_in_engine(&mut self, track_index: usize) {
        if let Some(track) = self.nav.tracks.get(track_index) {
            self.nav.wavetable_engines.built(track);
        }
    }

    /// A track's plugin has been replaced by a fresh one: the next
    /// reconcile pass sends what the panel names.
    pub(crate) fn forget_engine_tables(&mut self, track_id: usize) {
        self.nav.wavetable_engines.forget(track_id);
    }
}
