//! App methods: a held clip's loop — `o` turns it on and off. The loop
//! itself is `phosphor_app::state`'s (see `Clip::toggle_loop`); this is
//! the key, the undo step, the engine and the words.

use super::*;

impl App {
    /// `o` on a held clip: loop its first stretch across its span, or stop
    /// looping. Turning it on changes nothing that plays — the loop is as
    /// long as the clip — so the next `L` is what makes the repeats.
    pub(crate) fn toggle_clip_loop(&mut self, clip_idx: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(clip) = self.nav.tracks.get(track_idx).and_then(|t| t.clips.get(clip_idx)) else { return };
        if clip.audio.is_some() {
            self.flash("audio clips can't loop yet");
            return;
        }
        // Every linked copy loops with it.
        if self.refuse_link_room((track_idx, clip_idx), 0, clip.length_ticks, "loop") {
            return;
        }
        let undo_before = self.nav.undo_checkpoint(self.nav.clip_edit_scope(track_idx, clip_idx));
        let Some(clip) = self.nav.tracks.get_mut(track_idx).and_then(|t| t.clips.get_mut(clip_idx)) else { return };
        let looping = clip.toggle_loop();
        let (number, start, period) = (clip.number, clip.start_tick, clip.content_ticks());
        self.commit_clip_edit(undo_before, if looping { "loop clip" } else { "stop clip loop" }, (track_idx, clip_idx));
        self.flash(if looping {
            let words = crate::state::span_words(&self.nav.tempo, start, start + period);
            format!("clip {number} loops {words} \u{b7} L stretches it")
        } else {
            format!("clip {number} stops looping \u{b7} its span stays")
        });
    }
}
