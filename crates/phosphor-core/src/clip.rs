//! MIDI clip: a sequence of timestamped MIDI events on a timeline.
//!
//! Clips are owned by the audio thread for recording and playback.
//! The UI receives read-only snapshots via a channel.
//!
//! A clip on an audio track is the same clip — position, length, index —
//! carrying a recording ([`ClipAudio`]) instead of events, so every road a
//! clip already travels (move, trim, paste, undo, delete) carries the sound
//! with it.

use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;

use crate::note_pressure::NotePressure;

mod record_buffer;
pub use record_buffer::{commit_passes, commit_take, playable, RecordBuffer, SORT_BUDGET_PER_EVENT};

/// Whether `status` is a key's own pressure (polyphonic aftertouch, `0xAn`).
#[must_use]
pub const fn is_key_pressure(status: u8) -> bool {
    status & 0xF0 == 0xA0
}

/// A single MIDI event within a clip, positioned by tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipEvent {
    /// Absolute tick position within the clip (0 = clip start).
    pub tick: i64,
    pub status: u8,
    pub data1: u8,
    pub data2: u8,
    /// The percent chance a note-on plays — see [`crate::chance`]. Always
    /// [`crate::chance::ALWAYS`] on every other event. Rides in what was
    /// padding, so the event is no bigger for it.
    pub chance: u8,
}

impl ClipEvent {
    /// Any event, sure to play.
    #[must_use]
    pub const fn new(tick: i64, status: u8, data1: u8, data2: u8) -> Self {
        Self { tick, status, data1, data2, chance: crate::chance::ALWAYS }
    }

    /// A note's strike, with the chance it plays.
    #[must_use]
    pub const fn note_on(tick: i64, note: u8, velocity: u8, chance: u8) -> Self {
        Self { tick, status: 0x90, data1: note, data2: velocity, chance }
    }

    /// A note's release.
    #[must_use]
    pub const fn note_off(tick: i64, note: u8) -> Self {
        Self::new(tick, 0x80, note, 0)
    }
}

/// The sound an audio clip plays.
///
/// The clip's own start and length place it; this says what is heard from
/// its first tick: the buffer from `source_start` on, at `gain`. The
/// recording plays at its own speed from that point — an audio clip does
/// not follow the tempo — so the frame under any tick is a fact about time,
/// not about beats.
///
/// The buffer travels behind an [`Arc`] under the ownership contract in
/// [`phosphor_plugin::sample`]: the UI keeps a reference to every buffer
/// it sends, so the clones and drops the audio thread makes are refcounts.
#[derive(Debug, Clone)]
pub struct ClipAudio {
    pub pcm: Arc<SamplePcm>,
    /// The frame of `pcm` heard at the clip's first tick, in the buffer's
    /// own frames. A recording's latency compensation and a trimmed left
    /// edge both live here. Negative when the recording begins after the
    /// clip does — a later take stacked on an earlier one — which is
    /// silence until it starts.
    pub source_start: i64,
    /// Clip gain, linear.
    pub gain: f32,
    /// The player's fades, and whether the fade-in crosses with the clip
    /// before — see [`crate::fade`].
    pub fades: crate::fade::ClipFades,
}

impl ClipAudio {
    /// `pcm` from `source_start` at `gain`, with no fades of the player's.
    #[must_use]
    pub fn plain(pcm: Arc<SamplePcm>, source_start: i64, gain: f32) -> Self {
        Self { pcm, source_start, gain, fades: crate::fade::ClipFades::NONE }
    }

    /// Whether `next`, starting where this ends `frames` engine frames
    /// after this one's first tick at `rate`, plays on from the very frame
    /// this stops: the same buffer at the same gain, from where this has
    /// reached in it — to within the frame a cut's rounding leaves — with
    /// no fade of the player's on the seam. What the razor leaves when it
    /// cuts a recording, and nothing else can make by chance: such a seam
    /// is no edge at all.
    #[must_use]
    pub fn plays_on(&self, frames: f64, next: &ClipAudio, rate: u32) -> bool {
        if !Arc::ptr_eq(&self.pcm, &next.pcm) || self.gain != next.gain {
            return false;
        }
        // A fade the player put on the seam makes it an edge after all.
        if self.fades.fade_out.is_on() || next.fades.fade_in.is_on() {
            return false;
        }
        let ratio = f64::from(self.pcm.sample_rate) / f64::from(rate.max(1));
        let reached = self.source_start as f64 + frames * ratio;
        (reached - next.source_start as f64).abs() <= 1.0
    }
}

/// A recorded MIDI clip.
#[derive(Debug, Clone)]
pub struct MidiClip {
    /// Where this clip starts on the timeline (absolute ticks).
    pub start_tick: i64,
    /// Length in ticks. Events beyond this are ignored on playback.
    pub length_ticks: i64,
    /// Events sorted by tick (relative to start_tick).
    pub events: Vec<ClipEvent>,
    /// The recording, on an audio track's clip. `None` everywhere else.
    pub audio: Option<ClipAudio>,
    /// Whether the region's own first and last frames fade — on for a
    /// recording, whose ends are cuts through a sound; off for a render
    /// (a frozen track), whose ends are the song's. The fades a playback
    /// start inside it, a jump, a loop's seam and a stop make are the
    /// transport's and happen either way. See `mixer::audio_clips`.
    pub edge_fades: bool,
    /// The run of razor pieces this audio clip plays in, as the front end
    /// worked it out when the clips last changed — so the audio thread
    /// reads its ends instead of walking the pieces. `None` for a clip
    /// alone, or one not told yet.
    pub run: Option<ClipRun>,
}

/// A run of audio clips that play one recording on from each other — the
/// pieces the razor cut from one clip: its first and last clip, by their
/// place in the track's list, and the ticks it starts and ends on. The
/// ticks let the engine see a run gone stale (a clip moved, one added
/// before it) and fall back to finding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRun {
    pub head: usize,
    pub tail: usize,
    pub start: i64,
    pub end: i64,
}

/// Which controller stream an event belongs to, for thinning and for
/// chasing a controller's value into a range: a control change is one
/// stream per controller number, and a key's pressure one stream per key,
/// while pitch bend and channel pressure carry their value in the data
/// bytes and are one stream each.
pub fn control_stream(e: &ClipEvent) -> (u8, u8) {
    match e.status & 0xF0 {
        0xB0 => (0xB0, e.data1),
        0xA0 => (0xA0, e.data1 & 0x7F),
        other => (other, 0),
    }
}

/// Where an event sorts among its neighbours on the same tick: note-offs
/// first, then controllers — a mod value or a bend is *state*, set before
/// the strike that should hear it — then note-ons, then a key's pressure,
/// which presses the voice its strike just started and so needs the strike
/// first. Without the off-first rule, a repeated note whose off and
/// re-strike share a tick reaches the instrument as on, on, off, off, and
/// the second strike is eaten.
pub fn same_tick_order(status: u8) -> u8 {
    match status & 0xF0 {
        0x80 => 0,
        0x90 => 2,
        0xA0 => 3,
        _ => 1,
    }
}

/// Put a clip's events in the order they play: by tick, and on one tick by
/// [`same_tick_order`]. Done where the events are built, before they go to
/// the audio thread — a sort there would be work in the callback that
/// grows with the clip, and a stable sort's scratch buffer an allocation.
pub fn sort_clip_events(events: &mut [ClipEvent]) {
    events.sort_by_key(|e| (e.tick, same_tick_order(e.status)));
}

/// Whether events are in the order [`sort_clip_events`] puts them in.
pub fn clip_events_sorted(events: &[ClipEvent]) -> bool {
    events.is_sorted_by_key(|e| (e.tick, same_tick_order(e.status)))
}

impl MidiClip {
    pub fn new(start_tick: i64, length_ticks: i64, mut events: Vec<ClipEvent>) -> Self {
        sort_clip_events(&mut events);
        Self { start_tick, length_ticks, events, audio: None, edge_fades: true, run: None }
    }

    /// End tick (exclusive).
    pub fn end_tick(&self) -> i64 {
        self.start_tick + self.length_ticks
    }

    /// Events that fall within a tick range [from, to), each paired with the
    /// absolute song tick it happens at.
    ///
    /// An iterator rather than a list, because this is called once per clip
    /// per audio callback and collecting into a `Vec` is a trip to the
    /// allocator on the audio thread. Absolute ticks rather than offsets
    /// because that is what
    /// [`crate::pattern::PlaybackWindow::sample_offset`] takes, and clips and
    /// patterns go through the same one.
    ///
    /// A binary search to the window's first event, then only the events
    /// inside it: O(log n + k) per clip per block, however dense the clip —
    /// a held key's pressure makes clips far longer than their notes. The
    /// events are in tick order wherever a clip is made (see
    /// [`sort_clip_events`] and [`playable`]).
    pub fn events_between(
        &self,
        from_tick: i64,
        to_tick: i64,
    ) -> impl Iterator<Item = (i64, &ClipEvent)> {
        let start = self.start_tick;
        let first = self.events.partition_point(|e| start + e.tick < from_tick);
        self.events[first..]
            .iter()
            .map(move |e| (start + e.tick, e))
            .take_while(move |(tick, _)| *tick < to_tick)
    }

    /// Get events that fall within a tick range [from, to).
    /// Returns events with tick offsets relative to `from` for sample-accurate placement.
    pub fn events_in_range(&self, from_tick: i64, to_tick: i64) -> Vec<(i64, &ClipEvent)> {
        self.events_between(from_tick, to_tick)
            .map(|(tick, e)| (tick - from_tick, e))
            .collect()
    }
}

/// A read-only snapshot of clip data, sent from audio thread to UI.
#[derive(Debug, Clone)]
pub struct ClipSnapshot {
    pub track_id: usize,
    pub clip_index: usize,
    pub start_tick: i64,
    pub length_ticks: i64,
    pub event_count: usize,
    /// Simplified note data for piano roll display.
    pub notes: Vec<NoteSnapshot>,
    /// The performance controllers — control change, pitch bend, channel
    /// pressure — in ticks from the clip's start. They travel with the clip
    /// through every edit, which is what keeps a recorded wheel sweep alive
    /// past the first note deleted after it. A key's pressure is not here:
    /// it is on its note.
    pub controls: Vec<ClipEvent>,
    /// Whether the engine put this take on the track itself, to play until
    /// the front end's copy replaces it: the engine then holds one clip
    /// more than the front end had, which its resync has to count.
    pub played: bool,
}

/// A note in a clip, in ticks from the clip's start — the same ruler the
/// controls use, and the same ruler the audio thread plays from. The screen
/// converts to fractions at the moment of drawing and nowhere else.
///
/// `PartialEq` is exact, which is right for the one place it is used:
/// deciding whether an undo checkpoint saw any change at all.
#[derive(Clone, PartialEq)]
pub struct NoteSnapshot {
    pub note: u8,
    pub velocity: u8,
    /// Ticks from the clip's start.
    pub start_tick: i64,
    /// Length in ticks. Never below 1.
    pub duration_ticks: i64,
    /// A muted note stays in the clip — visible, editable, selectable — but
    /// produces no events for the audio thread. The audition-an-edit flag.
    pub muted: bool,
    /// The percent chance the note plays each time it comes round — see
    /// [`crate::chance`]. [`crate::chance::ALWAYS`] for every note a
    /// player records, draws or imports.
    pub chance: u8,
    /// The key's pressure while the note is held, in ticks from its start
    /// — part of the note, so it goes wherever the note goes. See
    /// [`crate::note_pressure`].
    pub pressure: NotePressure,
    /// Where the note was played, as how far from where it is now — what
    /// quantize aims from, so quantizing again at a softer strength works
    /// from the performance, not from the last quantize. Zero on a note
    /// quantize never moved. It rides with the note through a move or a
    /// paste.
    pub played: Played,
}

/// Written as the derived form was before a note kept where it was played,
/// naming `played` only when it says something: a frozen track's saved
/// print of its key's notes is a hash of this text, so an old freeze
/// stays in date.
impl std::fmt::Debug for NoteSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("NoteSnapshot");
        s.field("note", &self.note)
            .field("velocity", &self.velocity)
            .field("start_tick", &self.start_tick)
            .field("duration_ticks", &self.duration_ticks)
            .field("muted", &self.muted)
            .field("chance", &self.chance)
            .field("pressure", &self.pressure);
        if !self.played.is_none() {
            s.field("played", &self.played);
        }
        s.finish()
    }
}

/// A note's played start and end, each as ticks from where the note
/// starts and ends now. See [`NoteSnapshot::played`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Played {
    pub start: i32,
    pub end: i32,
}

impl Played {
    /// A note where it was played.
    pub const NONE: Self = Self { start: 0, end: 0 };

    #[must_use]
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
}

impl NoteSnapshot {
    /// A sounding note that always plays — what recording, drawing and
    /// every import make.
    #[must_use]
    pub const fn new(note: u8, velocity: u8, start_tick: i64, duration_ticks: i64) -> Self {
        Self {
            note,
            velocity,
            start_tick,
            duration_ticks,
            muted: false,
            chance: crate::chance::ALWAYS,
            pressure: NotePressure::NONE,
            played: Played::NONE,
        }
    }

    /// The tick the note was played at — where quantize aims from.
    #[must_use]
    pub fn played_start(&self) -> i64 {
        self.start_tick + i64::from(self.played.start)
    }

    /// The tick just past where the note was played to.
    #[must_use]
    pub fn played_end(&self) -> i64 {
        self.end_tick() + i64::from(self.played.end)
    }

    /// Put the note at `start` for `duration`, remembering where it was
    /// played: the played edges stay where they were in time.
    pub fn place_keeping_played(&mut self, start: i64, duration: i64) {
        let (played_start, played_end) = (self.played_start(), self.played_end());
        self.start_tick = start;
        self.duration_ticks = duration.max(1);
        self.played = Played {
            start: (played_start - start).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            end: (played_end - self.end_tick()).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        };
    }

    /// Move the note's front edge to `start`, its end where it was, and
    /// its pressure where it was in time — the points a trim passes stay
    /// on the note, to come back if the edge does.
    pub fn trim_front(&mut self, start: i64) {
        let end = self.end_tick();
        self.pressure = self.pressure.shifted(self.start_tick - start);
        self.start_tick = start;
        self.duration_ticks = end - start;
        // A front set by hand, or by a cut, is where the note starts now:
        // nothing earlier for quantize to go back to.
        self.played.start = 0;
    }

    /// Where the note starts as a fraction of the clip — the screen's ruler.
    #[must_use]
    pub fn start_frac(&self, length_ticks: i64) -> f64 {
        self.start_tick as f64 / length_ticks.max(1) as f64
    }

    /// The note's length as a fraction of the clip — the screen's ruler.
    #[must_use]
    pub fn duration_frac(&self, length_ticks: i64) -> f64 {
        self.duration_ticks as f64 / length_ticks.max(1) as f64
    }

    /// The tick just past the note's end.
    #[must_use]
    pub fn end_tick(&self) -> i64 {
        self.start_tick + self.duration_ticks
    }

    /// Convert edited NoteSnapshots back to ClipEvents for the audio thread.
    /// Each note produces a note-on and note-off event, and the key's
    /// pressure between them.
    pub fn to_clip_events(notes: &[NoteSnapshot], length_ticks: i64) -> Vec<ClipEvent> {
        let mut events = Vec::with_capacity(notes.len() * 2);
        for n in notes {
            if n.muted {
                continue;
            }
            let on_tick = n.start_tick;
            // One tick shy of the end, never at it: playback windows are
            // [from, to), and the window that ends at the loop point
            // excludes its own last tick — an off placed exactly there is
            // never delivered, and everything downstream that tracks held
            // notes (an arpeggiator's pool, most of all) holds the note
            // forever.
            let off_tick = n.end_tick().min(length_ticks - 1).max(on_tick + 1);
            events.push(ClipEvent::note_on(on_tick, n.note, n.velocity, n.chance));
            events.push(ClipEvent::note_off(off_tick, n.note));
            events.extend(n.pressure.events(n.note, on_tick, off_tick));
        }
        // Offs before ons at the same tick — see [`same_tick_order`].
        events.sort_by_key(|e| (e.tick, same_tick_order(e.status)));
        events
    }
}

impl ClipSnapshot {
    pub fn from_clip(track_id: usize, clip_index: usize, clip: &MidiClip) -> Self {
        let mut notes = Vec::new();

        // Note-ons waiting for their offs; the strike carries the note's
        // velocity and its chance.
        let mut pending: Vec<ClipEvent> = Vec::new();
        let mut controls = Vec::new();
        let note_of = |on: &ClipEvent, end: i64| NoteSnapshot {
            chance: on.chance,
            ..NoteSnapshot::new(on.data1, on.data2, on.tick, (end - on.tick).max(1))
        };

        for event in &clip.events {
            let status = event.status & 0xF0;
            match status {
                0x90 if event.data2 > 0 => pending.push(*event),
                0x90 | 0x80 => {
                    // Note off — find matching pending note
                    if let Some(pos) = pending.iter().position(|on| on.data1 == event.data1) {
                        let on = pending.remove(pos);
                        notes.push(note_of(&on, event.tick));
                    }
                }
                _ => controls.push(*event),
            }
        }

        // Close any pending notes at clip end
        for on in pending {
            notes.push(note_of(&on, clip.length_ticks));
        }
        // A key's pressure goes onto its note; the rest are the clip's.
        let (pressure, controls): (Vec<ClipEvent>, Vec<ClipEvent>) =
            controls.into_iter().partition(|e| is_key_pressure(e.status));
        crate::note_pressure::attach(&mut notes, pressure.iter());

        Self {
            track_id,
            clip_index,
            start_tick: clip.start_tick,
            length_ticks: clip.length_ticks,
            event_count: clip.events.len(),
            notes,
            controls,
            played: false,
        }
    }
}

#[cfg(test)]
mod tests;
