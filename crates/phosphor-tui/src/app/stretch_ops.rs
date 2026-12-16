//! App methods: loops following the song's tempo.
//!
//! The work is `phosphor_app::stretch`'s. This is the glue that runs it once
//! a frame — collect a render that has finished, bring every synced sound
//! up to date, ask for what is still missing — and hands the engine the
//! pads whose sound changed. The audio thread only ever re-points a pad at
//! a buffer the UI already holds, through the same command every pad edit
//! uses.

use super::*;

use phosphor_app::sampler::SamplerState;
use phosphor_app::stretch::follow;

impl App {
    /// Once a frame: every sampler's synced sounds onto the renders for the
    /// song's tempo, as they become ready.
    ///
    /// The pass is a walk over the kit's layers, a few hundred at most, and
    /// sends nothing unless something changed. Because it runs every frame,
    /// every road that changes what a loop should play — a tempo change, a
    /// sync or bpm turned, a sound loaded or chopped, an undo, a session
    /// opened — is followed by the same one, with nothing to remember.
    pub(crate) fn follow_tempo(&mut self) {
        self.stretch.poll();
        let song_bpm = self.nav.tempo.base_bpm();
        let mut jobs = Vec::new();
        let mut changed = Vec::new();
        for (track_idx, track) in self.nav.tracks.iter_mut().enumerate() {
            if let Some(sampler) = track.sampler.as_deref_mut() {
                if follow::follow_sampler(sampler, song_bpm, &self.stretch, &mut jobs) {
                    changed.push(track_idx);
                }
            }
        }
        self.stretch.want(jobs, std::time::Instant::now());
        for track_idx in changed {
            let pads = self.nav.tracks[track_idx].sampler.as_deref().map(SamplerState::sounding_pads);
            if let Some(pads) = pads {
                self.sync_sampler_pads(track_idx, pads);
            }
        }
    }

    /// The song's tempo and bar, as a loaded sound's guess is made against:
    /// the tempo pads follow, and how many quarter notes its first bar holds.
    pub(crate) fn guess_context(&self) -> (f64, f64) {
        let map = &self.nav.tempo;
        let quarters = map.signature_at(0).bar_ticks() as f64 / phosphor_core::transport::Transport::PPQ as f64;
        (map.base_bpm(), quarters)
    }
}
