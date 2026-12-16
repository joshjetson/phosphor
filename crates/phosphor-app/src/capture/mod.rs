//! Capture: keep what was just played (Space+K), recording or not.
//!
//! Everything a keyboard plays goes into a ring here as it arrives — notes,
//! the sustain pedal, the mod wheel, bend and aftertouch — whether or not
//! anything is recording. Space+K turns the newest phrase in it into a clip
//! on the track it was played to, the way Ableton's Capture MIDI does: it
//! lands where it was played, layers over what is there, and never erases.
//!
//! # Where the notes come from
//!
//! The ring is filled on the UI thread from the MIDI tap — the copy of the
//! stream the app already reads for step record and learning. Each message
//! is placed on the song the way the recorder places it: from the block the
//! recorder last drained MIDI at, by its age and the plugins' delay
//! ([`played_tick`]), with the recorder's own arithmetic.
//!
//! What is learned is not here: a learned knob or pad, and anything played
//! while a learn is listening (the ruler's chord row, the progression
//! editor, a sampler zone's root, source mode) or in the practice room,
//! never reaches [`Capture::push`] — the app's tap routing returns first.
//! What is played while recording is the recorder's, and is marked kept as
//! it arrives ([`Capture::mark_recorded`]).
//!
//! # What is kept
//!
//! [`Capture::phrase`] picks the newest phrase; [`take`] turns it into a
//! clip through the recorder's own commit ([`RecordBuffer`]), and the app
//! lands that through the same road a recorded pass takes
//! (`NavState::land_take`): record quantize, the merge into touching clips,
//! one undo step.
//!
//! [`RecordBuffer`]: phosphor_core::clip::RecordBuffer

mod take;

pub use take::{take, How, Song, Take, MAX_BARS};

use phosphor_core::clip::RecordBuffer;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

/// The most events the ring holds — the recorder's own capacity, so a
/// phrase that fits a take fits here.
const CAPACITY: usize = 16_384;

/// How far back a capture reaches: ten minutes.
const MAX_AGE_MICROS: u64 = 10 * 60 * 1_000_000;

/// How many runs back a stop is remembered.
const RUN_ENDS: usize = 8;

/// One message as played: when it arrived, where on the song that was,
/// which track it was played to and whether the transport was rolling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Played {
    /// Its place in the stream; ring slot and "kept up to" both count it.
    seq: u64,
    /// Arrival, in `phosphor_midi::clock::now_micros` time.
    pub stamp: u64,
    /// Where on the song it was played — meaningful only while rolling.
    pub tick: i64,
    /// The mixer id of the track the keyboard played, if any.
    pub track: Option<usize>,
    /// Which run of the transport it was played in; 0 is stopped. A new
    /// number every time the transport starts, so "since the transport
    /// last started" is one comparison.
    pub run: u32,
    pub status: u8,
    pub data1: u8,
    pub data2: u8,
}

impl Played {
    /// A note-on with a velocity: the thing a phrase is made of.
    #[must_use]
    pub fn is_note_on(&self) -> bool {
        self.status & 0xF0 == 0x90 && self.data2 > 0
    }
}

/// Why Space+K found nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Empty {
    /// No note in the ring at all, or none in the last ten minutes.
    NothingPlayed,
    /// Every note there is was kept already.
    AlreadyKept,
}

/// The newest phrase, ready to become a clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    /// The track the newest note was played to.
    pub track: Option<usize>,
    /// The run it was played in; 0 is stopped.
    pub run: u32,
    /// Where its run ended — the clock and the tick at the stop — when the
    /// transport has stopped since; a key still down is let go there, as
    /// the recorder lets it go. `None` while the phrase is still playing.
    pub end: Option<(u64, i64)>,
    /// Its events, oldest first.
    pub events: Vec<Played>,
}

/// The last keep, so that undoing it lets the same notes be kept again —
/// as Ableton's capture allows — without the marker forgetting anything
/// else.
#[derive(Debug, Clone, Copy)]
struct Kept {
    /// The undo step the keep made.
    step: u64,
    /// The marker before the keep, and after it.
    before: u64,
    after: u64,
    /// What the keep cell lit for before it.
    fresh: Option<Played>,
}

/// The ring, the transport's runs and the "kept up to" marker.
pub struct Capture {
    ring: Box<[Played]>,
    /// The sequence number the next event gets.
    next: u64,
    /// Events below this were cleared with the song they were played to.
    floor: u64,
    /// Events below this were kept, or recorded.
    kept_to: u64,
    /// The last keep, while nothing has moved the marker since.
    last: Option<Kept>,
    /// The run now; 0 while stopped.
    run: u32,
    /// Runs started so far.
    runs: u32,
    /// Where the last few runs got to — run, clock, tick — by run number,
    /// so a phrase whose transport has stopped since closes at the stop.
    ends: [(u32, u64, i64); RUN_ENDS],
    /// The track the keyboard plays now, by mixer id.
    track: Option<usize>,
    /// The newest note-on not yet kept: what the transport's `keep` cell
    /// lights for, read every frame without walking the ring.
    fresh: Option<Played>,
}

/// The ring is sixteen thousand events; a debug print of the app's state
/// says where it is rather than listing them.
impl std::fmt::Debug for Capture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Capture")
            .field("next", &self.next)
            .field("kept_to", &self.kept_to)
            .field("run", &self.run)
            .field("track", &self.track)
            .finish_non_exhaustive()
    }
}

impl Default for Capture {
    fn default() -> Self {
        Self::new()
    }
}

impl Capture {
    /// The ring is made once, here, at its full size.
    #[must_use]
    pub fn new() -> Self {
        Self {
            ring: vec![Played::default(); CAPACITY].into_boxed_slice(),
            next: 0,
            floor: 0,
            kept_to: 0,
            last: None,
            run: 0,
            runs: 0,
            ends: [(0, 0, 0); RUN_ENDS],
            track: None,
            fresh: None,
        }
    }

    /// Say which track the keyboard now plays — the selected one.
    pub fn set_track(&mut self, track: Option<usize>) {
        self.track = track;
    }

    /// Follow the transport: a start begins a new run, and while it rolls
    /// the run's end moves with `at` — the playhead's tick and the clock
    /// then. Called every frame and before every push, so a stop and a
    /// start between two notes is never missed.
    pub fn follow_transport(&mut self, rolling: bool, (tick, stamp): (i64, u64)) {
        if !rolling {
            self.run = 0;
            return;
        }
        if self.run == 0 {
            self.runs += 1;
            self.run = self.runs;
        }
        self.ends[self.run as usize % RUN_ENDS] = (self.run, stamp, tick);
    }

    /// Keep one message: what the recorder keeps ([`RecordBuffer::keeps`]),
    /// refused here as there. A full ring overwrites its oldest.
    pub fn push(&mut self, stamp: u64, tick: i64, status: u8, data1: u8, data2: u8) {
        if !RecordBuffer::keeps(status) {
            return;
        }
        let played = Played { seq: self.next, stamp, tick, track: self.track, run: self.run, status, data1, data2 };
        self.ring[(self.next % CAPACITY as u64) as usize] = played;
        self.next += 1;
        if played.is_note_on() {
            self.fresh = Some(played);
        }
    }

    /// The last keep, when `holds` says its undo step has left the song —
    /// undone — and nothing has been kept or recorded since.
    fn undone(&self, holds: impl Fn(u64) -> bool) -> Option<&Kept> {
        self.last.as_ref().filter(|k| self.kept_to == k.after && !holds(k.step))
    }

    /// Where "kept" ends, an undone keep given back.
    fn kept_to(&self, holds: impl Fn(u64) -> bool) -> u64 {
        self.undone(holds).map_or(self.kept_to, |k| k.before)
    }

    /// The newest note not yet kept, while it is young enough to keep.
    /// `holds` answers whether an undo step is still in the song.
    #[must_use]
    pub fn waiting(&self, now: u64, holds: impl Fn(u64) -> bool) -> Option<&Played> {
        let given_back = self.undone(holds).and_then(|k| k.fresh.as_ref());
        self.fresh.as_ref().or(given_back).filter(|p| now.saturating_sub(p.stamp) <= MAX_AGE_MICROS)
    }

    /// Forget everything played so far — a song opened or started anew.
    pub fn clear(&mut self) {
        self.floor = self.next;
        self.kept_to = self.next;
        self.last = None;
        self.fresh = None;
    }

    /// Mark everything played so far as kept by Space+K, whose undo step is
    /// `step`: undoing that step lets these notes be kept again.
    pub fn mark_kept(&mut self, step: u64, holds: impl Fn(u64) -> bool) {
        let before = self.kept_to(&holds);
        let fresh = self.fresh.or_else(|| self.undone(&holds).and_then(|k| k.fresh));
        self.kept_to = self.next;
        self.last = Some(Kept { step, before, after: self.next, fresh });
        self.fresh = None;
    }

    /// Mark everything played so far as the recorder's: a take already
    /// holds it, and keeping it again would double every note.
    pub fn mark_recorded(&mut self) {
        self.kept_to = self.next;
        self.last = None;
        self.fresh = None;
    }

    /// The events still in the ring and younger than ten minutes, newest
    /// first, with whether each was kept already.
    fn newest_first(&self, now: u64, kept_to: u64) -> impl Iterator<Item = (&Played, bool)> {
        let oldest = self.floor.max(self.next.saturating_sub(CAPACITY as u64));
        (oldest..self.next)
            .rev()
            .map(|seq| &self.ring[(seq % CAPACITY as u64) as usize])
            .take_while(move |p| now.saturating_sub(p.stamp) <= MAX_AGE_MICROS)
            .map(move |p| (p, p.seq < kept_to))
    }

    /// The newest phrase not yet kept: everything played to the track the
    /// newest note went to, back to where the keyboard was last on another
    /// track, in the same state of the transport as that note. A rolling
    /// phrase reaches back to the start of its run; a stopped one is all of
    /// it here, and [`take`] finds where it began. `holds` answers whether
    /// an undo step is still in the song.
    ///
    /// # Errors
    ///
    /// [`Empty`] when there is no note to keep.
    pub fn phrase(&self, now: u64, holds: impl Fn(u64) -> bool) -> Result<Phrase, Empty> {
        let kept_to = self.kept_to(holds);
        let newest = match self.newest_first(now, kept_to).find(|(p, _)| p.is_note_on()) {
            None => return Err(Empty::NothingPlayed),
            Some((_, true)) => return Err(Empty::AlreadyKept),
            Some((p, false)) => *p,
        };
        let mut events: Vec<Played> = self
            .newest_first(now, kept_to)
            .take_while(|(_, kept)| !kept)
            .map(|(p, _)| *p)
            // After the newest note, anything played to another track or
            // in another state of the transport — a wheel moved on the next
            // track along, a pedal let up after a stop — is not this
            // phrase's, and does not end it either.
            .filter(|p| p.seq <= newest.seq || (p.track == newest.track && p.run == newest.run))
            // Before it, the phrase ends where the keyboard was on another
            // track; a rolling one ends where its run began, too.
            .take_while(|p| p.track == newest.track && (newest.run == 0 || p.run == newest.run))
            // A stopped phrase passes over the runs played inside it.
            .filter(|p| p.run == newest.run)
            .collect();
        events.reverse();
        let end = (newest.run != 0 && newest.run != self.run)
            .then(|| self.ends[newest.run as usize % RUN_ENDS])
            .filter(|&(run, _, _)| run == newest.run)
            .map(|(_, stamp, tick)| (stamp, tick));
        Ok(Phrase { track: newest.track, run: newest.run, end, events })
    }
}

/// Where on the song a message arriving at `stamp` was played: walked from
/// an anchor — a tick and the clock at that tick — by the time between, and
/// back by the plugins' delay, with the recorder's own arithmetic
/// ([`phosphor_core::mixer`]); folded into the loop when the walk leaves it.
///
/// While the transport rolls, the anchor is the block the recorder last
/// drained MIDI at ([`phosphor_core::transport::Anchor`]), so a note lands
/// where the recorder would put it, however late the screen reads it.
#[must_use]
pub fn played_tick(heard: &Heard<'_>, stamp: u64) -> i64 {
    use phosphor_core::mixer::{delay_ticks, ticks_in_micros};
    let (at, then) = heard.at;
    let rate = heard.sample_rate.max(1);
    let ticks_per_sample = heard.map.bpm_at(at) * Transport::PPQ as f64 / (60.0 * f64::from(rate));
    let walked = if stamp >= then {
        ticks_in_micros(stamp - then, ticks_per_sample, rate)
    } else {
        -ticks_in_micros(then - stamp, ticks_per_sample, rate)
    };
    let tick = at + walked - delay_ticks(heard.delay_frames, ticks_per_sample);
    match heard.looped {
        Some((start, end)) if end > start && (start..end).contains(&at) => {
            start + (tick - start).rem_euclid(end - start)
        }
        // Never before the song: a note struck as the transport started
        // belongs on its first tick, as the recorder clamps it to its take.
        _ => tick.max(0),
    }
}

/// What [`played_tick`] needs to know about the transport and the mix.
#[derive(Debug, Clone, Copy)]
pub struct Heard<'a> {
    /// A tick the playhead was at, and the clock then.
    pub at: (i64, u64),
    pub map: &'a TempoMap,
    /// The plugins' delay, in frames.
    pub delay_frames: usize,
    pub sample_rate: u32,
    /// The loop's range, when it is on.
    pub looped: Option<(i64, i64)>,
}

#[cfg(test)]
mod tests;
