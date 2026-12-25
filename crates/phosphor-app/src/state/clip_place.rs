//! Where a clip lands: the clip you move wins.
//!
//! Every road a clip lands by — a drag dropped, a key that moves it along
//! its lane or to another track, a paste, a duplicate, a copy drag — and
//! every edge that grows into another clip obeys one rule, the one
//! Ableton, Bitwig and Logic's default keep: a track never holds two clips
//! on the same bars, so the part of any other clip the landing covers is
//! cut away. A clip running into the span keeps its start and ends where
//! the span begins (its loop kept); one running out of it starts where the
//! span ends; one across the whole span keeps both outer parts; one wholly
//! inside goes. A leftover shorter than a sixteenth goes with the covered
//! part, so nothing too small to see or grab is left behind.
//!
//! The one thing never cut is a linked copy: a cut would change every copy
//! or quietly break the link, so a landing on one is refused, in words.
//!
//! Everything here is a function of the navigation state and the song's
//! tempo map; the front end owns the questions (a frozen track), the undo
//! step, the engine and the words on the bottom bar.

use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

use super::{Clip, LinkCensus, NavState, TrackState};

/// The shortest piece of a covered clip worth keeping.
pub const SLIVER: i64 = Transport::PPQ / 4;

/// One clip to lay down: the track it lands on, and the clip with its
/// `start_tick` where it lands.
#[derive(Debug, Clone)]
pub struct Landing {
    pub track: usize,
    pub clip: Clip,
}

/// What a landing does to the clips it covers: how many are cut short or
/// in two, how many go whole, and the number of the first, for the words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cover {
    pub cut: usize,
    pub gone: usize,
    pub first: Option<usize>,
}

impl Cover {
    /// What the bottom bar adds to the words of a landing still to come:
    /// "cuts clip 3", "replaces clip 3", "cuts 2 clips". Empty when
    /// nothing is covered.
    #[must_use]
    pub fn words(&self) -> String {
        match (self.cut + self.gone, self.first) {
            (0, _) | (_, None) => String::new(),
            (1, Some(n)) if self.gone == 1 => format!(" \u{b7} replaces clip {n}"),
            (1, Some(n)) => format!(" \u{b7} cuts clip {n}"),
            (count, _) => format!(" \u{b7} cuts {count} clips"),
        }
    }

    /// The same once the landing is made, the clips numbered afresh in
    /// song order — so the number the clip had is not given, which would
    /// now name another.
    #[must_use]
    pub fn done_words(&self) -> String {
        match self.cut + self.gone {
            0 => String::new(),
            1 if self.gone == 1 => " \u{b7} replaced a clip".into(),
            1 => " \u{b7} cut a clip".into(),
            count => format!(" \u{b7} cut {count} clips"),
        }
    }
}

/// Why a track holds no clips — a group, a bus — or `None` when it does.
#[must_use]
pub fn clipless(track: &TrackState) -> Option<&'static str> {
    if track.is_live() {
        None
    } else if track.is_group() {
        Some("a group holds no clips \u{00b7} its tracks play the music")
    } else {
        Some("clips live on instrument and audio tracks")
    }
}

/// Why these clips are the wrong kind for the track — a recording on an
/// instrument track, notes on an audio one — or `None` when they are not.
#[must_use]
pub fn wrong_kind<'a>(track: &TrackState, mut clips: impl Iterator<Item = &'a Clip>) -> Option<&'static str> {
    clips.find_map(|c| kind_refusal(track, c.audio.is_some()))
}

/// Why a recording (`audio`) or a clip of notes cannot go on this track,
/// or `None` when it can.
#[must_use]
pub fn kind_refusal(track: &TrackState, audio: bool) -> Option<&'static str> {
    match (track.is_audio(), audio) {
        (true, false) => Some("notes go on instrument tracks \u{b7} this one plays recordings"),
        (false, true) => Some("recordings go on audio tracks \u{b7} Space A makes one"),
        _ => None,
    }
}

/// The words for a linked copy in a landing's way.
fn linked_words(number: usize) -> String {
    format!("linked clip {number} is in the way \u{b7} c unlinks it")
}

impl Clip {
    /// Where this clip ends.
    #[must_use]
    pub fn end_tick(&self) -> i64 {
        self.start_tick + self.length_ticks
    }

    /// Whether this clip shares any tick with `start..end`.
    #[must_use]
    pub fn meets(&self, start: i64, end: i64) -> bool {
        self.start_tick < end && start < self.end_tick()
    }

    /// The front edge moved to `new_start`, the end staying put: every
    /// note, hidden ones too, kept at its place in time — those before the
    /// new start hidden, to come back if the edge does — the controllers
    /// with them, and a recording playing from further in. What Ctrl+H/L
    /// does, and what a landing leaves of a clip running out of it. Not on
    /// a looped clip, whose repeats play from its start.
    pub fn trim_front(&mut self, new_start: i64, map: &TempoMap) {
        let old_start = self.start_tick;
        let new_len = self.end_tick() - new_start;
        for n in self.notes.iter_mut().chain(&mut self.hidden_notes) {
            n.start_tick += old_start - new_start;
        }
        self.resplit(new_len);
        for e in &mut self.controls {
            e.tick += old_start - new_start;
        }
        if let Some(audio) = self.audio.as_mut() {
            audio.shift_start(old_start, new_start, map);
        }
        self.start_tick = new_start;
        self.length_ticks = new_len;
        self.width = Clip::width_for(new_len);
    }

    /// The end moved to `new_end`, the start staying put: a looped clip
    /// plays its loop more or fewer times, and notes past the end hide.
    pub fn trim_end(&mut self, new_end: i64) {
        self.set_length(new_end - self.start_tick);
        self.width = Clip::width_for(self.length_ticks);
    }

    /// What is left of this clip once `start..end` is taken out of it: the
    /// part before, the part after, both, or nothing — never a piece
    /// shorter than a sixteenth. The part after a looped clip is cut from
    /// it as the razor cuts, its repeats laid out as notes.
    #[must_use]
    pub fn without(&self, start: i64, end: i64, map: &TempoMap) -> Vec<Clip> {
        let mut left = Vec::with_capacity(2);
        if start - self.start_tick >= SLIVER {
            let mut before = self.clone();
            before.trim_end(start);
            left.push(before);
        }
        if self.end_tick() - end >= SLIVER {
            let after = if self.loop_ticks.is_some() {
                self.cut_at(end, map).map(|(_, right)| right)
            } else {
                let mut after = Clip { link: None, ..self.clone() };
                after.trim_front(end, map);
                Some(after)
            };
            left.extend(after);
        }
        left
    }
}

impl NavState {
    /// Why `landings` cannot go down once the clips at `lifted` are taken
    /// up, in words — a track that holds no clips or not this kind, or a
    /// linked copy where one would land — or `None` when they can.
    #[must_use]
    pub fn landing_refusal(&self, lifted: &[(usize, usize)], landings: &[Landing]) -> Option<String> {
        for landing in landings {
            let Some(track) = self.tracks.get(landing.track) else { return Some("no track there".into()) };
            if let Some(words) = clipless(track).or_else(|| wrong_kind(track, std::iter::once(&landing.clip))) {
                return Some(words.into());
            }
            let (start, end) = (landing.clip.start_tick, landing.clip.end_tick());
            let spared = |c: usize| lifted.contains(&(landing.track, c));
            if let Some(words) = self.linked_in_span(landing.track, start, end, spared) {
                return Some(words);
            }
        }
        None
    }

    /// The words for a linked copy on track `track_idx` that `start..end`
    /// would cut — any clip but the ones `spared` picks — or `None`: the
    /// one clip a landing, or an edge growing into it, may never cut.
    #[must_use]
    pub fn linked_in_span(&self, track_idx: usize, start: i64, end: i64, spared: impl Fn(usize) -> bool) -> Option<String> {
        let census = LinkCensus::of(&self.tracks);
        let track = self.tracks.get(track_idx)?;
        let (_, clip) = track
            .clips
            .iter()
            .enumerate()
            .find(|&(c, clip)| !spared(c) && clip.meets(start, end) && census.live(clip).is_some())?;
        Some(linked_words(clip.number))
    }

    /// What `landings` would cut, once the clips at `lifted` are up: the
    /// clips they cover, each counted once.
    #[must_use]
    pub fn landing_cover(&self, lifted: &[(usize, usize)], landings: &[Landing]) -> Cover {
        let mut covered: Vec<(usize, usize)> = Vec::new();
        let mut cover = Cover::default();
        for landing in landings {
            let Some(track) = self.tracks.get(landing.track) else { continue };
            let (start, end) = (landing.clip.start_tick, landing.clip.end_tick());
            for (c, clip) in track.clips.iter().enumerate() {
                let at = (landing.track, c);
                if lifted.contains(&at) || covered.contains(&at) || !clip.meets(start, end) {
                    continue;
                }
                covered.push(at);
                cover.first.get_or_insert(clip.number);
                // Gone when no piece of it is left — none a sliver or more,
                // as `Clip::without` keeps them.
                if start - clip.start_tick < SLIVER && clip.end_tick() - end < SLIVER {
                    cover.gone += 1;
                } else {
                    cover.cut += 1;
                }
            }
        }
        cover
    }

    /// Take the clips at `lifted` up, make room for each landing by cutting
    /// away what it covers, and lay it down; every track touched is put in
    /// song order and numbered again. As [`Self::landing_refusal`] allows:
    /// no checks here, no undo step, no engine. Answers where each landing
    /// is now, in the order given.
    pub fn land(&mut self, lifted: &[(usize, usize)], landings: Vec<Landing>) -> Vec<(usize, usize)> {
        let mut lifted = lifted.to_vec();
        // From the back, so each index is still the clip it names.
        lifted.sort_unstable_by(|a, b| b.cmp(a));
        for &(t, c) in &lifted {
            if c < self.tracks.get(t).map_or(0, |track| track.clips.len()) {
                self.tracks[t].clips.remove(c);
            }
        }
        let placed: Vec<(usize, i64)> = landings.iter().map(|l| (l.track, l.clip.start_tick)).collect();
        let mut touched: Vec<usize> = lifted.iter().map(|&(t, _)| t).collect();
        for landing in landings {
            let (start, end) = (landing.clip.start_tick, landing.clip.end_tick());
            self.make_room(landing.track, start, end, None);
            self.tracks[landing.track].clips.push(landing.clip);
            touched.push(landing.track);
        }
        touched.sort_unstable();
        touched.dedup();
        for &t in &touched {
            self.order_track_clips(t);
        }
        placed
            .into_iter()
            .map(|(t, start)| (t, self.tracks[t].clips.iter().position(|c| c.start_tick == start).unwrap_or(0)))
            .collect()
    }

    /// Cut `start..end` out of every clip on track `track_idx` but the one
    /// at `keep`: what a landing, or an edge growing into its neighbours,
    /// makes room with. Leaves the track's clips out of order when a clip
    /// is cut in two; the caller orders them. Answers whether any changed.
    pub fn make_room(&mut self, track_idx: usize, start: i64, end: i64, keep: Option<usize>) -> bool {
        let map = std::sync::Arc::clone(&self.tempo);
        let Some(track) = self.tracks.get_mut(track_idx) else { return false };
        if !track.clips.iter().enumerate().any(|(c, clip)| Some(c) != keep && clip.meets(start, end)) {
            return false;
        }
        let clips = std::mem::take(&mut track.clips);
        let mut kept = Vec::with_capacity(clips.len() + 1);
        for (c, clip) in clips.into_iter().enumerate() {
            if Some(c) == keep || !clip.meets(start, end) {
                kept.push(clip);
            } else {
                kept.extend(clip.without(start, end, &map));
            }
        }
        track.clips = kept;
        true
    }
}

#[cfg(test)]
#[path = "clip_place_tests.rs"]
mod tests;
