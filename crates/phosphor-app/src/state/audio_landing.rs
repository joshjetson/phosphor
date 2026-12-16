//! A recorded take arriving from the writer, put on its track's timeline.
//!
//! Audio takes do not merge the way MIDI overdubs do. A take recorded over
//! an audio clip that is already there stacks on it, newest on top and
//! playing — every pass of a loop is one more take of the same bars, and
//! `[`/`]` choose between them. A take over empty bars is a clip of its
//! own. A take over more than one clip folds them into one: the first
//! grows to hold them all, and every take of the others joins its stack,
//! each playing where it played — two clips sounding one under the other
//! would be two performances at once. Either way the landing is one step
//! on the undo stack, the layer `u` peels.

use super::{AudioClip, Clip, NavState};
use crate::audio_track::recorder::Landed;
use crate::state::tick_after_frames;

/// Where a take landed on its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// On top of the clip at this index.
    Stacked(usize),
    /// As a new clip, at the end of the track's list.
    New(usize),
    /// On top of the clip at this index, which took in `absorbed` more
    /// clips the take was recorded over: the track's list is shorter by
    /// that many.
    Folded { index: usize, absorbed: usize },
}

impl NavState {
    /// Put a finished take on its track: stacked on the audio clip it was
    /// recorded over — which grows to hold it, and folds in any other clip
    /// it was recorded over too — or a new clip of its own. Answers the
    /// track and where, or `None` when the track has gone.
    pub fn receive_audio_take(&mut self, landed: Landed) -> Option<(usize, Placed)> {
        let track_idx = self
            .tracks
            .iter()
            .position(|t| t.mixer_id == Some(landed.track_id) && t.is_audio())?;
        let map = std::sync::Arc::clone(&self.tempo);
        let pcm = landed.take.pcm.as_ref()?;
        // What is heard of the take: everything after its delay, as long as
        // it lasts in time from where it starts, tempo changes and all.
        let heard = pcm.frames() as i64 - landed.take.skip;
        let start = landed.start_tick;
        let end = tick_after_frames(&map, start, heard, pcm.sample_rate).max(start + 1);
        let length = end - start;

        let before = self.undo_checkpoint(super::undo::UndoScope::TrackClips { track_idx });
        let track = &mut self.tracks[track_idx];
        let under: Vec<usize> = (0..track.clips.len())
            .filter(|&i| {
                let c = &track.clips[i];
                c.audio.is_some() && c.start_tick < end && start < c.start_tick + c.length_ticks
            })
            .collect();
        let placed = match under.split_first() {
            Some((&index, rest)) => {
                // From the back, so the first keeps its index.
                let others: Vec<Clip> = rest.iter().rev().map(|&i| track.clips.remove(i)).collect();
                let clip = &mut track.clips[index];
                let lo = others.iter().map(|c| c.start_tick).fold(start, i64::min);
                let hi = others.iter().map(|c| c.start_tick + c.length_ticks).fold(end, i64::max);
                let audio = clip.audio.as_mut()?;
                // A take that began before the clip moves its left edge
                // back; the takes already there keep their time.
                if lo < clip.start_tick {
                    let grow = clip.start_tick - lo;
                    audio.shift_start(clip.start_tick, lo, &map);
                    clip.start_tick = lo;
                    clip.length_ticks += grow;
                }
                clip.length_ticks = clip.length_ticks.max(hi - clip.start_tick);
                // A folded clip's takes, as it played them: its trim is
                // where each was heard from at its first tick.
                for other in others.iter().rev() {
                    let Some(folded) = other.audio.as_ref() else { continue };
                    for take in &folded.takes {
                        let take = super::AudioTake { skip: take.skip + folded.trim, ..take.clone() };
                        audio.stack(take, other.start_tick, clip.start_tick, &map);
                    }
                }
                audio.stack(landed.take, start, clip.start_tick, &map);
                clip.width = Clip::of_notes(0, clip.length_ticks, Vec::new()).width;
                if others.is_empty() {
                    Placed::Stacked(index)
                } else {
                    for (i, clip) in track.clips.iter_mut().enumerate() {
                        clip.number = i + 1;
                    }
                    Placed::Folded { index, absorbed: others.len() }
                }
            }
            None => {
                let mut clip = Clip::of_audio(start, length, AudioClip::of_take(landed.take));
                clip.number = track.clips.len() + 1;
                track.clips.push(clip);
                Placed::New(track.clips.len() - 1)
            }
        };
        self.commit_undo_take(before);
        Some((track_idx, placed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AudioTake, TrackState};
    use phosphor_core::project::TrackKind;
    use phosphor_core::transport::Transport;
    use phosphor_plugin::sample::SamplePcm;
    use std::sync::Arc;

    const BAR: i64 = Transport::PPQ * 4;

    fn nav() -> NavState {
        let mut track = TrackState::new("vox", 0, true, TrackKind::Audio, Vec::new());
        track.mixer_id = Some(7);
        NavState::new(vec![track])
    }

    /// A bar at 120 bpm, 48 kHz, after `skip` frames of delay.
    fn landed(start_tick: i64, skip: i64) -> Landed {
        let frames = 96_000 + skip as usize;
        Landed {
            track_id: 7,
            start_tick,
            take: AudioTake {
                path: "audio-1.wav".into(),
                pcm: Some(Arc::new(SamplePcm { data: vec![0.1; frames], channels: 1, sample_rate: 48_000.0 })),
                skip,
            },
        }
    }

    #[test]
    fn loop_passes_stack_on_one_clip_newest_on_top_each_an_undo_step() {
        let mut nav = nav();
        assert_eq!(nav.receive_audio_take(landed(0, 480)), Some((0, Placed::New(0))));
        assert_eq!(nav.receive_audio_take(landed(0, 480)), Some((0, Placed::Stacked(0))));
        let clip = &nav.tracks[0].clips[0];
        assert_eq!((clip.start_tick, clip.length_ticks), (0, BAR));
        let audio = clip.audio.as_ref().unwrap();
        assert_eq!((audio.takes.len(), audio.active), (2, 1));
        assert_eq!(audio.engine().unwrap().source_start, 480, "the delay was not skipped");
        assert!(nav.undo_stack.top_is_take());
        assert!(nav.undo_stack.pop_undo().is_some() && nav.undo_stack.top_is_take(), "two landings are not two steps");
    }

    #[test]
    fn a_take_over_empty_bars_is_a_clip_of_its_own() {
        let mut nav = nav();
        nav.receive_audio_take(landed(0, 0));
        assert_eq!(nav.receive_audio_take(landed(BAR * 2, 0)), Some((0, Placed::New(1))));
        assert_eq!(nav.tracks[0].clips[1].number, 2);
    }

    /// A punch-in a beat into the bar, then a whole pass from its top: one
    /// clip, grown back to the top, each take playing where it was played.
    #[test]
    fn an_earlier_take_grows_the_clip_and_keeps_the_later_one_in_time() {
        let mut nav = nav();
        nav.receive_audio_take(landed(Transport::PPQ, 0));
        nav.receive_audio_take(landed(0, 0));
        let clip = &nav.tracks[0].clips[0];
        assert_eq!(clip.start_tick, 0);
        let audio = clip.audio.as_ref().unwrap();
        let first = AudioClip { active: 0, ..audio.clone() };
        // The punch-in's first frame is heard a beat (24 000 frames) in.
        assert_eq!(first.engine().unwrap().source_start, -24_000);
        assert_eq!(audio.engine().unwrap().source_start, 0);
    }

    /// A take over two clips folds them: one clip from the first's start to
    /// the second's end, holding both clips' takes where they played and
    /// the new one on top — nothing left sounding under it.
    #[test]
    fn a_take_over_two_clips_folds_them_into_one() {
        let mut nav = nav();
        nav.receive_audio_take(landed(0, 0));
        nav.receive_audio_take(landed(BAR * 2, 0));
        // A take from half way through the first to half way through the
        // second: two bars and a half... of which a bar is recorded.
        let mut long = landed(BAR / 2, 0);
        long.take.pcm = Some(Arc::new(SamplePcm { data: vec![0.3; 96_000 * 2], channels: 1, sample_rate: 48_000.0 }));
        assert_eq!(nav.receive_audio_take(long), Some((0, Placed::Folded { index: 0, absorbed: 1 })));
        let clips = &nav.tracks[0].clips;
        assert_eq!(clips.len(), 1, "a clip was left under the take");
        assert_eq!((clips[0].start_tick, clips[0].length_ticks), (0, BAR * 3));
        let audio = clips[0].audio.as_ref().unwrap();
        assert_eq!((audio.takes.len(), audio.active), (3, 2));
        // The second clip's take plays two bars (192 000 frames) in, as it
        // did; the new one half a bar in.
        let at = |i: usize| AudioClip { active: i, ..audio.clone() }.engine().unwrap().source_start;
        assert_eq!((at(0), at(1), at(2)), (0, -192_000, -48_000));
        assert!(nav.undo_stack.top_is_take());
    }

    #[test]
    fn a_take_for_a_track_that_has_gone_lands_nowhere() {
        let mut nav = nav();
        let mut stray = landed(0, 0);
        stray.track_id = 99;
        assert_eq!(nav.receive_audio_take(stray), None);
        assert!(!nav.undo_stack.can_undo());
    }
}
