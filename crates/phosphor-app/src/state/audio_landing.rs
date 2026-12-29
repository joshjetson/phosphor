//! A recorded take arriving from the writer, put on its track's timeline.
//!
//! Audio takes do not merge the way MIDI overdubs do. A take recorded over
//! an audio clip that is already there joins its stack of takes and plays
//! over the bars it was recorded on — the comp of [`super::comp`] — so
//! every pass of a loop is one more take of the same bars, the newest
//! playing, and a take punched into the middle of a clip replaces only the
//! middle, the old take still heard either side and crossfaded into. A take
//! over empty bars is a clip of its own. A take over more than one clip
//! folds them into one comp: every take of each joins the stack, and every
//! stretch the new take does not cover plays what it played. Either way the
//! landing is one step on the undo stack, the layer `u` peels.
//!
//! With the punch on, what is heard of a take is the brace: the sound it
//! caught past each edge stays hidden behind the clip's edges, which is
//! what its crossfades play.

use super::comp::{self, Comp};
use super::{AudioClip, Clip, NavState};
use crate::audio_track::recorder::Landed;
use crate::state::tick_after_frames;

/// Where a take landed on its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// In the comp that starts at this index — the clip it was recorded
    /// over, or the pieces of it.
    Stacked(usize),
    /// As a new clip, at the end of the track's list.
    New(usize),
    /// In the comp starting at this index, made of the clips it was
    /// recorded over.
    Folded(usize),
}

impl NavState {
    /// Put a finished take on its track: stacked on the audio clips it was
    /// recorded over, playing where it was recorded — the brace, with the
    /// punch on — or a new clip of its own. Answers the track and where,
    /// or `None` when the track has gone.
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
        // What of it is kept to be heard: all of it, or the punch's share.
        // A take with no sound inside the punch — stopped in the pre-roll —
        // is still a recording: it lands whole rather than being lost.
        let punch = self.landing_punch();
        let (lo, hi) = match punch {
            Some((from, to)) if start.max(from) < end.min(to) => (start.max(from), end.min(to)),
            _ => (start, end),
        };
        // A take is a whole number of frames, and a bar seldom is: a pass
        // ends a fraction of a tick off the loop's end, and a punch a block
        // off its edge. Within a seam's width of an edge already there —
        // the brace's, a recording's on this track — the stretch is that
        // edge, or a tick of the take before it is left playing there.
        let edges: Vec<i64> = [self.loop_editor.start_ticks(), self.loop_editor.end_ticks()]
            .into_iter()
            .chain(punch.into_iter().flat_map(|(from, to)| [from, to]))
            .chain(self.tracks[track_idx].clips.iter().filter(|c| c.audio.is_some()).flat_map(|c| [c.start_tick, c.end_tick()]))
            .collect();
        let snap = |tick: i64| {
            let near = comp::seam_ticks(&map, tick);
            edges.iter().copied().filter(|e| (e - tick).abs() <= near).min_by_key(|e| (e - tick).abs()).unwrap_or(tick)
        };
        let (lo, hi) = (snap(lo), snap(hi));
        let (lo, hi) = if hi > lo { (lo, hi) } else { (start, end) };

        let before = self.undo_checkpoint(super::undo::UndoScope::TrackClips { track_idx });
        let track = &mut self.tracks[track_idx];
        let under: Vec<usize> = (0..track.clips.len())
            .filter(|&i| {
                let c = &track.clips[i];
                c.audio.is_some() && c.start_tick < hi && lo < c.end_tick()
            })
            .collect();
        let mut comps: Vec<Comp> = under.iter().filter_map(|&i| Comp::of(&track.clips, i, &map)).collect();
        comps.dedup();
        let placed = match comps.as_slice() {
            [] => {
                let mut audio = AudioClip::of_take(landed.take);
                audio.shift_start(start, lo, &map);
                let mut clip = Clip::of_audio(lo, hi - lo, audio);
                clip.number = track.clips.len() + 1;
                track.clips.push(clip);
                Placed::New(track.clips.len() - 1)
            }
            found => {
                let folded = found.len() > 1;
                let comp = if folded { comp::fold(&mut track.clips, found, &map)? } else { found[0] };
                comp::grow(&mut track.clips, comp, lo, hi, &map);
                let take = comp::stack(&mut track.clips, comp, landed.take, start, &map);
                let comp = comp::swipe(&mut track.clips, comp, lo, hi, take, &map)?;
                if folded { Placed::Folded(comp.head) } else { Placed::Stacked(comp.head) }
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

    /// A punch-in a beat into the bar, then a whole pass from its top: the
    /// clip grown back to the top, the new pass playing the bar it was
    /// played on and the punch-in still heard after it.
    #[test]
    fn an_earlier_take_grows_the_clip_and_keeps_the_later_one_in_time() {
        let mut nav = nav();
        nav.receive_audio_take(landed(Transport::PPQ, 0));
        nav.receive_audio_take(landed(0, 0));
        let clips = &nav.tracks[0].clips;
        assert_eq!(clips[0].start_tick, 0);
        let audio = clips[0].audio.as_ref().unwrap();
        let first = AudioClip { active: 0, ..audio.clone() };
        // The punch-in's first frame is heard a beat (24 000 frames) in.
        assert_eq!(first.engine().unwrap().source_start, -24_000);
        assert_eq!(audio.engine().unwrap().source_start, 0);
        // Past the bar the new pass ran out: the punch-in plays its last
        // beat there, crossfaded in.
        assert_eq!((clips[1].start_tick, clips[1].end_tick()), (BAR, BAR + Transport::PPQ));
        assert_eq!(clips[1].audio.as_ref().unwrap().active, 0);
        assert!(clips[1].audio.as_ref().unwrap().fades.crosses());
    }

    /// A take over two clips folds them into one comp from the first's
    /// start to the second's end, holding both clips' takes where they
    /// played and the new one on top, playing where it was recorded — and
    /// what it did not cover still playing what it did.
    #[test]
    fn a_take_over_two_clips_folds_them_into_one_comp() {
        let mut nav = nav();
        nav.receive_audio_take(landed(0, 0));
        nav.receive_audio_take(landed(BAR * 2, 0));
        // A take from half way through the first to half way through the
        // second: two bars.
        let mut long = landed(BAR / 2, 0);
        long.take.pcm = Some(Arc::new(SamplePcm { data: vec![0.3; 96_000 * 2], channels: 1, sample_rate: 48_000.0 }));
        assert_eq!(nav.receive_audio_take(long), Some((0, Placed::Folded(0))));
        let clips = &nav.tracks[0].clips;
        let comp = Comp::of(clips, 0, &nav.tempo).unwrap();
        assert_eq!(comp.pieces().count(), clips.len(), "a clip was left outside the comp");
        assert_eq!((comp.start(clips), comp.end(clips)), (0, BAR * 3));
        assert_eq!(comp.takes(clips).len(), 3);
        let plays: Vec<_> = comp.stretches(clips).iter().map(|s| (s.from, s.to, s.take)).collect();
        assert_eq!(plays, [(0, BAR / 2, 0), (BAR / 2, BAR * 5 / 2, 2), (BAR * 5 / 2, BAR * 3, 1)]);
        // The second clip's take is heard two bars (192 000 frames) after
        // the comp's first tick, as it was; the new one half a bar in.
        let audio = clips[0].audio.as_ref().unwrap();
        let at = |i: usize| AudioClip { active: i, ..audio.clone() }.engine().unwrap().source_start;
        assert_eq!((at(0), at(1), at(2)), (0, -192_000, -48_000));
        assert!(nav.undo_stack.top_is_take());
    }

    /// A punch over bar 2 of a three-bar clip, the take caught a bar either
    /// side: bar 2 plays it, bars 1 and 3 the old take, both seams
    /// crossfaded, and the old take is still on the stack.
    #[test]
    fn a_punched_take_plays_only_inside_the_brace() {
        let mut nav = nav();
        let mut long = landed(0, 0);
        long.take.pcm = Some(Arc::new(SamplePcm { data: vec![0.1; 96_000 * 3], channels: 1, sample_rate: 48_000.0 }));
        nav.receive_audio_take(long);
        nav.loop_editor.set_region(BAR, BAR * 2);
        nav.punch = crate::state::punch::Punch::On { pre_roll: 1 };
        nav.note_recording_starts();
        // The brace moved on before the take landed: it lands against the
        // brace it was recorded under.
        nav.loop_editor.set_region(BAR * 8, BAR * 9);
        nav.punch = crate::state::punch::Punch::Off;
        let mut punched = landed(0, 0);
        punched.take.pcm = Some(Arc::new(SamplePcm { data: vec![0.5; 96_000 * 3], channels: 1, sample_rate: 48_000.0 }));
        assert_eq!(nav.receive_audio_take(punched), Some((0, Placed::Stacked(0))));
        let clips = &nav.tracks[0].clips;
        let comp = Comp::of(clips, 0, &nav.tempo).unwrap();
        let plays: Vec<_> = comp.stretches(clips).iter().map(|s| (s.from, s.to, s.take)).collect();
        assert_eq!(plays, [(0, BAR, 0), (BAR, BAR * 2, 1), (BAR * 2, BAR * 3, 0)]);
        assert!(clips[1].audio.as_ref().unwrap().fades.crosses() && clips[2].audio.as_ref().unwrap().fades.crosses());
    }

    /// A punched take with nothing inside the brace — stopped in the
    /// pre-roll — is still a recording: it lands whole, never lost.
    #[test]
    fn a_punched_take_stopped_before_the_brace_still_lands() {
        let mut nav = nav();
        nav.loop_editor.set_region(BAR * 8, BAR * 9);
        nav.punch = crate::state::punch::Punch::On { pre_roll: 1 };
        nav.note_recording_starts();
        assert_eq!(nav.receive_audio_take(landed(0, 0)), Some((0, Placed::New(0))));
        assert_eq!((nav.tracks[0].clips[0].start_tick, nav.tracks[0].clips[0].length_ticks), (0, BAR));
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
