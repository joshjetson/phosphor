//! The notes held on the keyboard or on a track Tune plays to, where the
//! corrected sound is.
//!
//! The corrected sound is `late` frames behind what comes in, so a note
//! struck at a frame is the voice's note from that frame plus `late` on:
//! each event waits in a small queue until its sound comes out. Notes are
//! song time, so a source track's own latency does not come into it.
//!
//! **Legato's gaps.** Notes played one after another rarely touch: the
//! last one lets go a few milliseconds before the next arrives. So the
//! notes last held stay the target for [`GRACE_S`] after the last is let
//! go, and the voice does not drop out between them.
//!
//! Everything is fixed arrays: built off the audio thread, then never
//! grown.

use phosphor_core::fx::NoteEvents;
use phosphor_plugin::MidiEvent;

/// How long the notes last held stay the target once all are let go.
pub const GRACE_S: f64 = 0.060;

/// Events waiting for their sound to come out: a block's worth of a busy
/// track, many times over.
const QUEUE: usize = 512;

pub(super) struct Held {
    /// Each key's count held, over every channel.
    keys: [u8; 128],
    /// Each pitch class's count of keys held.
    classes: [u8; 12],
    /// The notes last held and when they stop counting, once all are let
    /// go.
    grace: Option<(u16, u64)>,
    grace_frames: u64,
    /// The events in flight, by the frame they sound from, in arrival
    /// order: a ring.
    queue: [(u64, MidiEvent); QUEUE],
    head: usize,
    len: usize,
}

impl Held {
    pub fn new(sample_rate: f64) -> Self {
        let none = MidiEvent { sample_offset: 0, status: 0, data1: 0, data2: 0 };
        Self {
            keys: [0; 128],
            classes: [0; 12],
            grace: None,
            grace_frames: (GRACE_S * sample_rate) as u64,
            queue: [(0, none); QUEUE],
            head: 0,
            len: 0,
        }
    }

    /// Nothing held, nothing coming.
    pub fn clear(&mut self) {
        self.keys = [0; 128];
        self.classes = [0; 12];
        self.grace = None;
        self.head = 0;
        self.len = 0;
    }

    /// A block's notes, the block starting at frame `clock` of the effect's
    /// own count: each sounds `late` frames after it is struck. A queue
    /// full to the brim drops what comes.
    pub fn hear(&mut self, notes: &NoteEvents<'_>, frames: usize, clock: u64, late: usize) {
        for (frame, event) in notes.within(frames) {
            if self.len == QUEUE {
                break;
            }
            self.queue[(self.head + self.len) % QUEUE] = (clock + frame as u64 + late as u64, event);
            self.len += 1;
        }
    }

    /// Everything due by frame `now`, taken in; a grace run out, let go.
    pub fn advance(&mut self, now: u64) {
        while self.len > 0 && self.queue[self.head].0 <= now {
            let (at, event) = self.queue[self.head];
            self.head = (self.head + 1) % QUEUE;
            self.len -= 1;
            self.take(event, at);
        }
        if self.grace.is_some_and(|(_, until)| until <= now) {
            self.grace = None;
        }
    }

    /// The next frame after `now` where what is held changes: an event
    /// sounding, or a grace running out.
    pub fn next_change(&self, now: u64) -> Option<u64> {
        let due = (self.len > 0).then(|| self.queue[self.head].0).filter(|&at| at > now);
        let grace = self.grace.map(|(_, until)| until).filter(|&at| at > now);
        match (due, grace) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Whether nothing is held, coming or in its grace.
    pub fn is_idle(&self) -> bool {
        self.len == 0 && self.grace.is_none() && self.held() == 0
    }

    /// The pitch classes held, or last held within the grace: 0 for none.
    pub fn mask(&self) -> u16 {
        let held = self.held();
        if held != 0 { held } else { self.grace.map_or(0, |(mask, _)| mask) }
    }

    fn held(&self) -> u16 {
        (0..12).filter(|&c| self.classes[c] > 0).fold(0, |m, c| m | 1 << c)
    }

    fn take(&mut self, event: MidiEvent, at: u64) {
        let key = usize::from(event.data1 & 0x7F);
        match event.status & 0xF0 {
            0x90 if event.data2 > 0 => {
                if self.keys[key] == 0 {
                    self.classes[key % 12] += 1;
                }
                self.keys[key] = self.keys[key].saturating_add(1);
                self.grace = None;
            }
            0x80 | 0x90 => {
                if self.keys[key] > 0 {
                    let before = self.held();
                    self.keys[key] -= 1;
                    if self.keys[key] == 0 {
                        self.classes[key % 12] -= 1;
                    }
                    if self.held() == 0 {
                        self.grace = Some((before, at + self.grace_frames));
                    }
                }
            }
            // All notes off, all sound off: nothing held, no grace.
            0xB0 if matches!(event.data1, 120 | 123) => {
                self.keys = [0; 128];
                self.classes = [0; 12];
                self.grace = None;
            }
            _ => {}
        }
    }
}
