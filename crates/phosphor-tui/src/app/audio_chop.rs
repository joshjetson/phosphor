//! App methods: a clip on the timeline chopped onto a new Sampler track
//! under it — `C` on the clip, or auto chop in the effects browser —
//! through the chop screen the pad map's own `C` opens. An audio clip is
//! chopped as it plays; a clip of notes is played through its instrument
//! first (see `auto_chop`).
//!
//! The sampler is made first, as an ordinary new track and an ordinary
//! undo step, so the screen has a kit to land on and undo always knows
//! every track on the screen. While that step is still the newest, the
//! chop landing folds into it — one `u` takes the track, its pads, the
//! replay clip and the source's mute — and Esc takes it back off the stack
//! with the track, leaving nothing behind. Anything done in between keeps
//! the two apart, which is only ever a step more to undo, never a step
//! that lands on the wrong track.
//!
//! From the timeline the replay clip is on by default — the slices and the
//! notes that play them back are the point of chopping a part of a song,
//! as Live's slice to a new MIDI track has it — and it lies over the clip
//! it came from, each note where its slice was heard. With it written, the
//! chopped clip comes off its track in the same step, so the part is not
//! heard twice and the rest of that track plays on; `u` puts it back.
//!
//! The slices play the clip's sound as the clip played it, at its speed:
//! they are not given a tempo to stretch by, so the replay over the clip is
//! the clip again. They are the sound before the source's inserts, and the
//! sampler wears the source's chain and strip (see
//! `phosphor_app::bounce::take_strip`), so they go through what the part
//! went through. The pads hold the recording as a take of their own (see
//! `LayerState::from_recording`): the next save writes it to a file of the
//! sampler's, so the clip's file can go later without taking the pads'
//! sound.

use super::*;

use phosphor_app::sampler::chop::played::Played;
use phosphor_app::sampler::chop::replay::Over;
use phosphor_app::sampler::LayerState;

use crate::state::undo::{StateSlice, UndoScope};

/// The sampler made for a chop, while the chop is open on it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChopBridge {
    /// The sampler's mixer id.
    track_id: usize,
    /// The undo step that made it.
    step: u64,
    /// The clip it was made from, when it is a chop of the timeline.
    timeline: Option<Timeline>,
}

/// A chop's clip on the timeline.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timeline {
    /// The track the clip is on, by mixer id: muted when the replay takes
    /// its part.
    source_id: Option<usize>,
    /// Where the clip is, for the replay to lie over it.
    over: Over,
}

impl App {
    /// `C` on the clip `idx` of the track under the cursor: the chop screen
    /// on a new Sampler track, holding what the clip plays — or, for a clip
    /// of notes, what its instrument plays for them.
    pub(crate) fn chop_clip(&mut self, idx: usize) {
        let track_idx = self.nav.track_cursor;
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let Some(clip) = track.clips.get(idx) else { return };
        let Some(audio) = clip.audio.as_ref() else {
            return self.chop_note_clip(idx);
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
        let mono = pcm.channels == 1;
        let mut source = LayerState::from_recording(String::new(), pcm, start, end);
        // An audio track plays a mono take at full level on both sides; the
        // sampler pans a mono sound equal-power, 3 dB down each side in the
        // middle. The slices take the 3 dB back, so the part keeps its level
        // and the replay over the clip is the clip.
        source.gain = heard.gain * if mono { std::f32::consts::SQRT_2 } else { 1.0 };
        self.open_bridged_chop(track_idx, idx, source, None);
    }

    /// The new sampler under track `track_idx`, its undo step, and the chop
    /// screen on `source` — what clip `clip_idx` there plays — with the
    /// chords it played when it is a clip of notes.
    pub(crate) fn open_bridged_chop(&mut self, track_idx: usize, clip_idx: usize, source: LayerState, played: Option<Vec<Played>>) {
        let Some(track) = self.nav.tracks.get(track_idx) else { return };
        let Some(clip) = track.clips.get(clip_idx) else { return };
        let over = Over { start_tick: clip.start_tick, length_ticks: clip.length_ticks, origin: source.start_frame };
        let bar = self.nav.tempo.signature_at(clip.start_tick).bar_ticks().max(1);
        let bars = (clip.length_ticks as f64 / bar as f64).round().max(1.0) as u32;
        let timeline = Timeline { source_id: track.mixer_id, over };
        self.nav.track_cursor = track_idx;
        let Some(name) = self.open_chop_on_new_sampler(source, Some(timeline)) else { return };
        let Some(chop) = self.nav.sampler_chop.as_deref_mut() else { return };
        chop.plan.clip = true;
        chop.plan.set_bars(bars);
        match played {
            Some(played) => chop.plan.set_played(played),
            None => chop.plan.redetect(),
        }
        chop.clamp();
        let count = chop.plan.cuts().len();
        self.audition_chop_slice();
        self.flash(format!(
            "chop \u{00b7} {name} \u{00b7} {count} slice{} \u{00b7} the clip row replays them over the clip \u{00b7} c lands it",
            if count == 1 { "" } else { "s" },
        ));
    }

    /// A Sampler track after the one under the cursor, named for it
    /// (`drums-ch`), its undo step, and the chop screen on `source` over
    /// its pads — the pad map's own chop, on a kit made for it. Answers the
    /// name when the screen opened; when it would not (it said why) the kit
    /// goes again.
    pub(crate) fn open_chop_on_new_sampler(&mut self, mut source: LayerState, timeline: Option<Timeline>) -> Option<String> {
        let from = &self.nav.tracks.get(self.nav.track_cursor)?.name;
        let taken: Vec<&str> = self.nav.tracks.iter().map(|t| t.name.as_str()).collect();
        let name = phosphor_app::bounce::derived_name(from, "ch", &taken);
        source.name.clone_from(&name);
        let made = self.add_sampler_for_chop(&name, timeline.and_then(|t| t.source_id));
        self.push_new_track_step(made, "add track");
        self.nav.track_cursor = made;
        self.nav.show_current_track_controls();
        let step = self.nav.undo_stack.newest_id();
        self.chop_bridge = self.nav.tracks.get(made).and_then(|t| t.mixer_id).map(|track_id| ChopBridge { track_id, step, timeline });
        self.nav.unsaved_track = self.chop_bridge.map(|b| b.track_id);
        self.open_chop_screen(made, source);
        if self.nav.chop_here().is_none() {
            self.cancel_chop_bridge();
            return None;
        }
        Some(name)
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

    /// Where the replay goes for the chop open now: over its clip, when it
    /// is a chop of the timeline.
    pub(crate) fn bridge_over(&self) -> Option<Over> {
        let bridge = self.chop_bridge?;
        let open = self.nav.sampler_chop.as_deref()?;
        (open.track_id == bridge.track_id).then_some(bridge.timeline?.over)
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
        self.nav.unsaved_track = None;
    }

    /// The chop landed on the sampler at `track_idx`: when it is one made
    /// for it, and nothing came between, the track and its pads become one
    /// undo step — with the chopped clip taken off its track when the
    /// replay took its part. Answers the words for that (empty with none);
    /// `None` when the landing is a step of its own.
    ///
    /// Only that clip goes: the rest of its track plays on. The clip rides
    /// in the step, so `u` puts it back exactly; meanwhile the pads hold
    /// its sound.
    pub(crate) fn land_chop_bridge(&mut self, track_idx: usize, replayed: bool) -> Option<String> {
        let fresh = self.fresh_chop_bridge() == Some(track_idx);
        let bridge = self.chop_bridge.take()?;
        self.nav.unsaved_track = None;
        if !fresh {
            return None;
        }
        self.nav.undo_stack.pop_undo();
        let chopped = bridge.timeline.filter(|_| replayed).and_then(|t| {
            let source = self.nav.tracks.iter().position(|s| s.mixer_id.is_some() && s.mixer_id == t.source_id)?;
            let clip = self.nav.tracks[source].clips.iter().position(|c| c.start_tick == t.over.start_tick)?;
            Some((source, clip))
        });
        let Some((source, clip)) = chopped else {
            self.push_new_track_step(track_idx, "chop");
            return Some(String::new());
        };
        let clips_before = self.nav.undo_checkpoint(UndoScope::TrackClips { track_idx: source });
        let count = self.nav.tracks[source].clips.len();
        self.nav.tracks[source].clips.remove(clip);
        self.nav.order_track_clips(source);
        self.resync_track_clips_to_audio(source, count);
        let clips_after = StateSlice::capture(&self.nav, UndoScope::TrackClips { track_idx: source });
        let made = Box::new(self.nav.tracks[track_idx].clone());
        self.nav.push_undo_step(
            StateSlice::Group(vec![clips_before, StateSlice::Track { track_idx, track: None }]),
            StateSlice::Group(vec![StateSlice::Track { track_idx, track: Some(made) }, clips_after]),
            "chop",
        );
        let name = phosphor_app::state::elide_right(&self.nav.tracks[source].name, 10);
        Some(format!(" \u{b7} the clip came off {name}, so it doesn't play twice"))
    }
}
