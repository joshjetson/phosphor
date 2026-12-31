//! App methods: `C` on an audio clip — what the clip plays, chopped onto a
//! new Sampler track under it, through the chop screen the pad map's own
//! `C` opens.
//!
//! The sampler is made first, as an ordinary new track and an ordinary
//! undo step, so the screen has a kit to land on and undo always knows
//! every track on the screen. While that step is still the newest, the
//! chop landing folds into it — one `u` takes the track and its pads — and
//! Esc takes it back off the stack with the track, leaving nothing behind.
//! Anything done in between keeps the two apart, which is only ever a step
//! more to undo, never a step that lands on the wrong track.
//!
//! The pads hold the recording as a take of their own (see
//! `LayerState::from_recording`): the next save writes the sampler its own
//! copy, so the audio clip can be deleted later without taking the pads'
//! sound with it.

use super::*;

use phosphor_app::sampler::LayerState;

/// The sampler made for a chop, while the chop is open on it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChopBridge {
    /// The sampler's mixer id.
    track_id: usize,
    /// The undo step that made it.
    step: u64,
}

impl App {
    /// `C` on the audio clip `idx` of the track under the cursor: the
    /// chop screen, on a new Sampler track, holding what the clip plays,
    /// as long as the clip is.
    pub(crate) fn chop_audio_clip(&mut self, idx: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let Some(clip) = track.clips.get(idx) else { return };
        let Some(audio) = clip.audio.as_ref() else {
            return self.flash("C chops a recording \u{b7} this clip holds notes");
        };
        // Exactly what the engine plays for the clip: its take from where
        // the clip hears it — or, synced to the tempo, the stretched copy
        // it plays instead — at the clip's gain.
        let Some(heard) = audio.engine() else {
            return self.flash("this take's file is missing \u{b7} nothing to chop");
        };
        let pcm = heard.pcm;
        let frames = pcm.frames();
        let start = heard.source_start.clamp(0, frames as i64) as u64;
        let span = phosphor_app::state::frames_between(
            &self.nav.tempo,
            clip.start_tick,
            clip.start_tick + clip.length_ticks,
            pcm.sample_rate,
        );
        let end = (start + span.max(0) as u64).min(frames);
        if end <= start {
            return self.flash("nothing of the take plays in this clip");
        }
        let name = format!("{}-ch", phosphor_app::state::elide_right(&track.name, 9));
        let mut source = LayerState::from_recording(name.clone(), pcm, start, end);
        source.gain = heard.gain;
        let (song_bpm, quarters) = self.guess_context();
        source.guess_tempo(song_bpm, quarters);
        // The rest is the pad map's own chop, on a kit made for it.
        let made = self.add_sampler_for_chop(&name);
        self.push_new_track_step(made, "add track");
        self.nav.track_cursor = made;
        self.nav.show_current_track_controls();
        self.chop_bridge = self
            .nav
            .tracks
            .get(made)
            .and_then(|t| t.mixer_id)
            .map(|track_id| ChopBridge { track_id, step: self.nav.undo_stack.newest_id() });
        self.open_chop_screen(made, source);
        if self.nav.chop_here().is_none() {
            // The screen would not open — it said why — and the kit goes.
            self.cancel_chop_bridge();
        }
    }

    /// The row of the bridge's sampler, while the chop is open on it and
    /// the step that made it is still the newest.
    fn fresh_chop_bridge(&self) -> Option<usize> {
        let bridge = self.chop_bridge?;
        if self.nav.undo_stack.newest_id() != bridge.step {
            return None;
        }
        self.nav.tracks.iter().position(|t| t.mixer_id == Some(bridge.track_id))
    }

    /// Esc on the chop screen: a sampler made for it, untouched since,
    /// goes with it — off the screen and off the undo stack.
    pub(crate) fn cancel_chop_bridge(&mut self) {
        if let Some(idx) = self.fresh_chop_bridge() {
            self.nav.undo_stack.pop_undo();
            // Nothing has played through it: the song's sounding notes are
            // left ringing, not cut by a panic.
            self.remove_track_quietly(idx);
        }
        self.chop_bridge = None;
    }

    /// The chop landed on the sampler at `track_idx`: when it is one made
    /// for it, and nothing came between, the track and its pads become one
    /// undo step. Answers whether they did.
    pub(crate) fn land_chop_bridge(&mut self, track_idx: usize) -> bool {
        let fresh = self.fresh_chop_bridge() == Some(track_idx);
        self.chop_bridge = None;
        if fresh {
            self.nav.undo_stack.pop_undo();
            self.push_new_track_step(track_idx, "chop");
        }
        fresh
    }
}
