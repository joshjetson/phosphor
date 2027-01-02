//! What an audio track's clip holds: one or more recorded takes of the same
//! bars, which one is playing, and the clip's own gain and trim.
//!
//! A clip on an audio track is an ordinary [`super::Clip`] — moved, trimmed,
//! copied, deleted and undone by the same roads as any other — with one of
//! these riding on it. Loop passes recorded into the same bars stack here as
//! takes rather than merging the way MIDI overdubs do: two performances of
//! a vocal summed together are not a better vocal.
//!
//! # Where a take sits
//!
//! A recording does not follow the tempo, so a take is placed by frames:
//! `skip` is the frame of its file heard at the clip's first tick, before
//! any trim. The interface's round trip makes it positive — the head of the
//! file is the delay before the sound arrived — and a take that began after
//! the clip did makes it negative, silence until the take starts. Moving the
//! clip's left edge moves `trim`, the same for every take.

use std::path::PathBuf;
use std::sync::Arc;

use phosphor_core::clip::ClipAudio;
use phosphor_core::fade::ClipFades;
use phosphor_core::tempo_map::TempoMap;
use phosphor_plugin::sample::SamplePcm;

use crate::retune::TakeNotes;
use crate::stretch::{Follow, SyncMode};

/// One recorded performance.
#[derive(Debug, Clone)]
pub struct AudioTake {
    /// Where the file is, as the session stores it: relative to the
    /// session for a recording in its sidecar. A recording made before the
    /// song was ever saved names its scratch file until the save moves it.
    pub path: PathBuf,
    /// The audio, or `None` when the file was missing on load. A missing
    /// take keeps its place and its clip — drawn red, silent — so moving a
    /// folder back brings it back.
    pub pcm: Option<Arc<SamplePcm>>,
    /// The frame of the file heard at the clip's first tick, before the
    /// clip's trim — see the module's notes.
    pub skip: i64,
}

impl PartialEq for AudioTake {
    /// The same take is the same buffer, not an equal one: comparing two
    /// minutes of audio sample by sample on every undo checkpoint is the
    /// cost this avoids, and two separate recordings that happen to match
    /// are still two recordings.
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.skip == other.skip
            && match (&self.pcm, &other.pcm) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// The recording side of an audio track's clip.
#[derive(Debug, Clone)]
pub struct AudioClip {
    /// Every take, oldest first; the newest is the one on top.
    pub takes: Vec<AudioTake>,
    /// Which take plays.
    pub active: usize,
    /// Frames the left edge has moved by, later positive.
    pub trim: i64,
    /// Clip gain, linear.
    pub gain: f32,
    /// How the recording follows the song's tempo. Off for a recording,
    /// which was played at the song's tempo and stays put in time.
    pub sync: SyncMode,
    /// The tempo the recording was made at, once something knows it.
    pub bpm: Option<f64>,
    /// The player's fade-in and fade-out, and whether the fade-in crosses
    /// with the clip before — see [`super::audio_fade`]. Per clip, never
    /// shared by linked copies: a fade belongs to where a clip is placed.
    pub fades: ClipFades,
    /// What it plays in place of its take to follow the tempo map — see
    /// [`crate::stretch::follow`]: derived, rebuilt, never saved.
    pub follow: Option<Follow>,
    /// The take editor's notes, a take each that has been edited — see
    /// [`crate::retune`]. Per clip, as a comp's pieces each play their own
    /// take: a note moved in one piece is that piece's.
    pub pitch: Vec<TakeNotes>,
    /// Its take sung with those notes moved, once rendered: what the tempo
    /// follows in place of the take. Derived, like `follow`.
    pub tuned: Option<Follow>,
}

impl PartialEq for AudioClip {
    /// What the clip follows the tempo with, and its take sung again, are
    /// not settings — they are rebuilt from the ones that are — so a render
    /// landing is never an undo step.
    fn eq(&self, other: &Self) -> bool {
        self.takes == other.takes
            && self.active == other.active
            && self.trim == other.trim
            && self.gain == other.gain
            && self.sync == other.sync
            && self.bpm == other.bpm
            && self.fades == other.fades
            && self.pitch == other.pitch
    }
}

/// Frames of a recording at `rate` that pass between song ticks `from` and
/// `to`, through every tempo change between them — a recording keeps its
/// own clock and does not follow the tempo once it is made.
#[must_use]
pub fn frames_between(map: &TempoMap, from: i64, to: i64, rate: f32) -> i64 {
    ((map.seconds_at(to) - map.seconds_at(from)) * f64::from(rate)).round() as i64
}

/// The part of audio clip `clip` between ticks `from` and `to`, as a clip
/// of its own with every take: the edges move, the sound stays where it was
/// in time. `None` when the clip is not a recording or has nothing there.
#[must_use]
pub fn cut(clip: &super::Clip, from: i64, to: i64, map: &TempoMap) -> Option<super::Clip> {
    let audio = clip.audio.as_ref()?;
    let start = clip.start_tick.max(from);
    let end = (clip.start_tick + clip.length_ticks).min(to);
    if end <= start {
        return None;
    }
    let mut audio = audio.clone();
    audio.shift_start(clip.start_tick, start, map);
    // A piece keeps the fade of each end it keeps; a cut edge has none —
    // it joins the piece beside it seamlessly, or, where a cover took the
    // rest, keeps the anti-click fade every edge has.
    if start != clip.start_tick {
        audio.fades.fade_in = phosphor_core::fade::Fade::default();
        audio.fades.cross = false;
    }
    if end != clip.start_tick + clip.length_ticks {
        audio.fades.fade_out = phosphor_core::fade::Fade::default();
    }
    Some(super::Clip { number: clip.number, ..super::Clip::of_audio(start, end - start, audio) })
}

/// The song tick `frames` of a recording at `rate` after tick `from` — the
/// other way round.
#[must_use]
pub fn tick_after_frames(map: &TempoMap, from: i64, frames: i64, rate: f32) -> i64 {
    map.tick_at_seconds(map.seconds_at(from) + frames as f64 / f64::from(rate.max(1.0)))
}

impl AudioClip {
    /// The loudest a clip's gain goes, +12 dB — the sampler's ceiling, for
    /// the same reason: past the end of the travel is a level the player
    /// cannot turn back down by hand.
    pub const MAX_GAIN: f32 = 4.0;

    /// A clip of one take, at unity, playing it.
    #[must_use]
    pub fn of_take(take: AudioTake) -> Self {
        Self {
            takes: vec![take],
            active: 0,
            trim: 0,
            gain: 1.0,
            sync: SyncMode::Off,
            bpm: None,
            fades: ClipFades::NONE,
            follow: None,
            pitch: Vec::new(),
            tuned: None,
        }
    }

    /// The take editor's notes for the take that plays, once any was edited.
    #[must_use]
    pub fn take_notes(&self) -> Option<&TakeNotes> {
        self.pitch.iter().find(|n| n.take == self.active)
    }

    /// The same, to change.
    pub fn take_notes_mut(&mut self) -> Option<&mut TakeNotes> {
        let active = self.active;
        self.pitch.iter_mut().find(|n| n.take == active)
    }

    /// Keep `notes` as the notes of their take, in place of any before.
    pub fn set_take_notes(&mut self, notes: TakeNotes) {
        self.pitch.retain(|n| n.take != notes.take);
        self.pitch.push(notes);
    }

    /// Whether the take that plays has notes moved: the clip sings them.
    #[must_use]
    pub fn is_tuned(&self) -> bool {
        self.take_notes().is_some_and(TakeNotes::is_moved)
    }

    /// Take `take` has left the stack: its notes go, and the notes of the
    /// takes after it follow them down a place.
    pub fn take_removed(&mut self, take: usize) {
        self.pitch.retain(|n| n.take != take);
        for n in &mut self.pitch {
            if n.take > take {
                n.take -= 1;
            }
        }
    }

    /// What the clip hears as its take: the take sung with its notes
    /// moved, once that is rendered and while they are; else the take.
    #[must_use]
    pub fn heard_take(&self, take: &Arc<SamplePcm>) -> Arc<SamplePcm> {
        match &self.tuned {
            Some(t) if self.is_tuned() && t.is_of(take) => Arc::clone(&t.pcm),
            _ => Arc::clone(take),
        }
    }

    /// The take that plays.
    #[must_use]
    pub fn active_take(&self) -> Option<&AudioTake> {
        self.takes.get(self.active)
    }

    /// Whether the take that plays has no audio behind it.
    #[must_use]
    pub fn is_missing(&self) -> bool {
        self.active_take().is_none_or(|t| t.pcm.is_none())
    }

    /// What the engine plays for this clip, or `None` when the take is
    /// missing — the clip keeps its place and stays silent.
    ///
    /// A synced clip plays its render from where its first frame landed on
    /// it; with sync off — even before the next pass lets go of the render —
    /// it plays its take. Either way the take is the one its pitch edits
    /// are sung into, once that render has landed.
    #[must_use]
    pub fn engine(&self) -> Option<ClipAudio> {
        let take = self.active_take()?;
        let pcm = self.heard_take(take.pcm.as_ref()?);
        let source_start = take.skip + self.trim;
        let mut heard = match &self.follow {
            Some(f) if self.sync != SyncMode::Off && f.is_of(&pcm) => {
                ClipAudio::plain(Arc::clone(&f.pcm), f.moved(source_start), self.gain)
            }
            _ => ClipAudio::plain(pcm, source_start, self.gain),
        };
        heard.fades = self.fades;
        Some(heard)
    }

    /// Stack a take recorded from song tick `take_start` onto this clip,
    /// which starts at `clip_start`, on top, playing. `skip` is the take's
    /// own — the frames of interface delay at its head.
    pub fn stack(&mut self, take: AudioTake, take_start: i64, clip_start: i64, map: &TempoMap) {
        let take = self.aligned(take, take_start, clip_start, map);
        self.takes.push(take);
        self.active = self.takes.len() - 1;
    }

    /// `take`, recorded from song tick `take_start`, as this clip — which
    /// starts at `clip_start` — would hold it: its skip counted from the
    /// clip's first tick before the trim, as every take's is.
    #[must_use]
    pub fn aligned(&self, mut take: AudioTake, take_start: i64, clip_start: i64, map: &TempoMap) -> AudioTake {
        let rate = take.pcm.as_ref().map_or(48_000.0, |p| p.sample_rate);
        take.skip += frames_between(map, take_start, clip_start, rate) - self.trim;
        take
    }

    /// Play the take `steps` away from the one playing, stopping at either
    /// end. Answers whether it moved.
    pub fn step_take(&mut self, steps: i32) -> bool {
        let last = self.takes.len().saturating_sub(1) as i64;
        let next = (self.active as i64 + i64::from(steps)).clamp(0, last) as usize;
        let moved = next != self.active;
        self.active = next;
        moved
    }

    /// The clip's first tick moved from `from` to `to`: what it plays from
    /// moves with it, so the sound stays where it was and only the edge
    /// moves. A recording that keeps its own clock moves by the time
    /// between the two ticks, tempo changes and all; one synced to the
    /// tempo moves by those beats at its own tempo — the frames that now
    /// fill them — or every hit after the edge slides off its beat.
    pub fn shift_start(&mut self, from: i64, to: i64, map: &TempoMap) {
        self.trim += self.trim_moved(from, to, map);
    }

    /// How far [`Self::shift_start`] moves the trim for an edge moved from
    /// `from` to `to` — the frames between them, as this clip counts them.
    #[must_use]
    pub fn trim_moved(&self, from: i64, to: i64, map: &TempoMap) -> i64 {
        let rate = self.rate();
        match crate::stretch::synced(self.sync, self.bpm) {
            Some((_, bpm)) => {
                let beats = (to - from) as f64 / phosphor_core::transport::Transport::PPQ as f64;
                (beats * 60.0 / bpm * f64::from(rate)).round() as i64
            }
            None => frames_between(map, from, to, rate),
        }
    }

    /// The rate its recordings are at: the first take's with audio behind
    /// it, or 48 kHz when none has.
    #[must_use]
    pub fn rate(&self) -> f32 {
        self.takes.iter().find_map(|t| t.pcm.as_ref()).map_or(48_000.0, |p| p.sample_rate)
    }

    /// Give the recording a tempo to stretch from, if it has none: the
    /// song's at `clip_start`, which is what it was played to.
    pub fn ensure_tempo(&mut self, map: &TempoMap, clip_start: i64) {
        if self.bpm.is_none() {
            self.bpm = Some(crate::stretch::clamp_source_bpm(map.bpm_at(clip_start)));
        }
    }

    /// Every buffer this clip holds, every take included.
    pub fn buffers(&self) -> impl Iterator<Item = &Arc<SamplePcm>> {
        self.takes.iter().filter_map(|t| t.pcm.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::transport::Transport;

    /// 120 bpm all through.
    fn steady() -> TempoMap {
        TempoMap::constant(12_000)
    }

    fn take(frames: usize) -> AudioTake {
        AudioTake {
            path: PathBuf::from("t.wav"),
            pcm: Some(Arc::new(SamplePcm { data: vec![0.5; frames], channels: 1, sample_rate: 48_000.0 })),
            skip: 100,
        }
    }

    #[test]
    fn the_engine_plays_the_active_take_past_its_skip_and_trim() {
        let mut clip = AudioClip::of_take(take(10));
        clip.stack(take(20), 0, 0, &steady());
        clip.trim = 5;
        let engine = clip.engine().unwrap();
        assert_eq!(engine.pcm.frames(), 20, "the newest take is on top");
        assert_eq!(engine.source_start, 105);
        assert!(clip.step_take(-1));
        assert_eq!(clip.engine().unwrap().pcm.frames(), 10);
        assert!(!clip.step_take(-1), "stepping past the oldest take moved");
    }

    /// A clip synced from 100 bpm in a 120 song: its edge moved a beat
    /// moves into the recording by a beat at 100 — 28 800 frames, not the
    /// 24 000 a beat of the song lasts.
    #[test]
    fn a_synced_clip_trims_by_its_own_beats() {
        let mut clip = AudioClip::of_take(take(96_000));
        clip.sync = crate::stretch::SyncMode::Beats;
        clip.bpm = Some(100.0);
        clip.shift_start(0, Transport::PPQ, &steady());
        assert_eq!(clip.engine().unwrap().source_start, 100 + 28_800);
    }

    #[test]
    fn a_missing_take_keeps_its_place_and_plays_nothing() {
        let mut gone = take(10);
        gone.pcm = None;
        let clip = AudioClip::of_take(gone);
        assert!(clip.is_missing());
        assert!(clip.engine().is_none());
    }

    #[test]
    fn moving_the_left_edge_moves_what_plays_from_by_the_same_time() {
        let mut clip = AudioClip::of_take(take(96_000));
        // One beat at 120 bpm is half a second: 24 000 frames at 48 kHz.
        clip.shift_start(0, Transport::PPQ, &steady());
        assert_eq!(clip.engine().unwrap().source_start, 100 + 24_000);
        // Past the head of the take is silence before it, not a clamp.
        clip.shift_start(Transport::PPQ, -Transport::PPQ, &steady());
        assert_eq!(clip.engine().unwrap().source_start, 100 - 24_000);
    }

    /// Across a tempo change the edge moves by the time the bars between
    /// take at their own tempos: a beat at 120 then a beat at 60 is a
    /// second and a half of the take.
    #[test]
    fn the_left_edge_moves_by_time_across_a_tempo_change() {
        use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};
        let map = TempoMap::new(
            vec![
                TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                TempoPoint { tick: Transport::PPQ, centibpm: 6_000, ramp: false },
            ],
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
        );
        let mut clip = AudioClip::of_take(take(200_000));
        clip.shift_start(0, Transport::PPQ * 2, &map);
        assert_eq!(clip.engine().unwrap().source_start, 100 + 72_000);
        assert_eq!(tick_after_frames(&map, 0, 72_000, 48_000.0), Transport::PPQ * 2);
    }

    /// A take that began a beat after the clip, stacked on a trimmed clip,
    /// still sounds at the tick it was played on.
    #[test]
    fn a_later_take_stacked_on_a_clip_plays_where_it_was_played() {
        let mut clip = AudioClip::of_take(take(96_000));
        clip.trim = 1_000;
        clip.stack(take(48_000), Transport::PPQ, 0, &steady());
        // At the clip's first tick the new take is a beat (24 000 frames)
        // away from starting, less its own 100 frames of delay.
        assert_eq!(clip.engine().unwrap().source_start, 100 - 24_000);
    }
}
