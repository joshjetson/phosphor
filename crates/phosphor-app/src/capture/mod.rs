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
//! stream the app already reads for step record and learning — so the audio
//! thread does no new work for it. Each message is placed on the song the
//! way the recorder places it: walked back from the playhead by its age and
//! by the plugins' delay ([`played_tick`]), with the recorder's own
//! arithmetic.
//!
//! What is learned is not here: a learned knob or pad, and anything played
//! while a learn is listening (the ruler's chord row, the progression
//! editor, a sampler zone's root, source mode) or in the practice room,
//! never reaches [`Capture::push`] — the app's tap routing returns first.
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

use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

/// The most events the ring holds — the recorder's own capacity, so a
/// phrase that fits a take fits here.
const CAPACITY: usize = 16_384;

/// How far back a capture reaches: ten minutes.
const MAX_AGE_MICROS: u64 = 10 * 60 * 1_000_000;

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
    /// Its events, oldest first.
    pub events: Vec<Played>,
}

/// The ring, the transport's runs and the "kept up to" marker.
pub struct Capture {
    ring: Box<[Played]>,
    /// The sequence number the next event gets.
    next: u64,
    /// Events below this were cleared with the song they were played to.
    floor: u64,
    /// Events below this were kept. Undo does not move it back: undoing a
    /// capture and pressing Space+K again would otherwise keep it twice.
    kept_to: u64,
    /// The run now; 0 while stopped.
    run: u32,
    /// Runs started so far.
    runs: u32,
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
            run: 0,
            runs: 0,
            track: None,
            fresh: None,
        }
    }

    /// Say which track the keyboard now plays — the selected one.
    pub fn set_track(&mut self, track: Option<usize>) {
        self.track = track;
    }

    /// Follow the transport: a start begins a new run. Called every frame
    /// and before every push, so a stop and a start between two notes is
    /// never missed.
    pub fn follow_transport(&mut self, rolling: bool) {
        if !rolling {
            self.run = 0;
        } else if self.run == 0 {
            self.runs += 1;
            self.run = self.runs;
        }
    }

    /// Keep one message: a note, the sustain pedal or another controller,
    /// pitch bend or channel pressure — what the recorder keeps. Anything
    /// else is refused here, as there. A full ring overwrites its oldest.
    pub fn push(&mut self, stamp: u64, tick: i64, status: u8, data1: u8, data2: u8) {
        if !matches!(status & 0xF0, 0x80 | 0x90 | 0xB0 | 0xD0 | 0xE0) {
            return;
        }
        let played = Played {
            seq: self.next,
            stamp,
            tick,
            track: self.track,
            run: self.run,
            status,
            data1,
            data2,
        };
        self.ring[(self.next % CAPACITY as u64) as usize] = played;
        self.next += 1;
        if played.is_note_on() {
            self.fresh = Some(played);
        }
    }

    /// The newest note not yet kept, while it is young enough to keep.
    #[must_use]
    pub fn waiting(&self, now: u64) -> Option<&Played> {
        self.fresh.as_ref().filter(|p| now.saturating_sub(p.stamp) <= MAX_AGE_MICROS)
    }

    /// Forget everything played so far — a song opened or started anew.
    pub fn clear(&mut self) {
        self.floor = self.next;
        self.kept_to = self.next;
        self.fresh = None;
    }

    /// Mark everything played so far as kept.
    pub fn mark_kept(&mut self) {
        self.kept_to = self.next;
        self.fresh = None;
    }

    /// The events still in the ring and younger than ten minutes, newest
    /// first, with whether each was kept already.
    fn newest_first(&self, now: u64) -> impl Iterator<Item = (&Played, bool)> {
        let oldest = self.floor.max(self.next.saturating_sub(CAPACITY as u64));
        (oldest..self.next)
            .rev()
            .map(|seq| &self.ring[(seq % CAPACITY as u64) as usize])
            .take_while(move |p| now.saturating_sub(p.stamp) <= MAX_AGE_MICROS)
            .map(|p| (p, p.seq < self.kept_to))
    }

    /// The newest phrase not yet kept: everything played to the track the
    /// newest note went to, back to where the keyboard was last on another
    /// track, in the same state of the transport as that note. A rolling
    /// phrase reaches back to the start of its run; a stopped one is all of
    /// it here, and [`take`] finds where it began.
    ///
    /// # Errors
    ///
    /// [`Empty`] when there is no note to keep.
    pub fn phrase(&self, now: u64) -> Result<Phrase, Empty> {
        let newest = self.newest_first(now).find(|(p, _)| p.is_note_on());
        let newest = match newest {
            None => return Err(Empty::NothingPlayed),
            Some((_, true)) => return Err(Empty::AlreadyKept),
            Some((p, false)) => *p,
        };
        let mut events: Vec<Played> = self
            .newest_first(now)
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
        Ok(Phrase { track: newest.track, run: newest.run, events })
    }
}

/// Where on the song a message arriving at `stamp` was played: the
/// playhead now, walked back by the message's age and by the plugins'
/// delay — the recorder's own arithmetic ([`phosphor_core::mixer`]) — and
/// folded into the loop when the walk crosses its start.
///
/// Read on the UI thread, where `position` is where the transport got to at
/// its last block, this can be up to one audio block later than the
/// recorder would place it; record quantize, or a block of a few
/// milliseconds, hides that.
#[must_use]
pub fn played_tick(heard: &Heard<'_>, stamp: u64) -> i64 {
    use phosphor_core::mixer::{delay_ticks, ticks_in_micros};
    let rate = heard.sample_rate.max(1);
    let ticks_per_sample = heard.map.bpm_at(heard.position) * Transport::PPQ as f64 / (60.0 * f64::from(rate));
    let age = heard.now.saturating_sub(stamp);
    let tick = heard.position
        - ticks_in_micros(age, ticks_per_sample, rate)
        - delay_ticks(heard.delay_frames, ticks_per_sample);
    match heard.looped {
        Some((start, end)) if end > start && tick < start && heard.position >= start => {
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
    /// The playhead.
    pub position: i64,
    /// The clock now.
    pub now: u64,
    pub map: &'a TempoMap,
    /// The plugins' delay, in frames.
    pub delay_frames: usize,
    pub sample_rate: u32,
    /// The loop's range, when it is on.
    pub looped: Option<(i64, i64)>,
}

#[cfg(test)]
mod tests;
