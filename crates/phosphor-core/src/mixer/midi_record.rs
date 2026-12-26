//! A track's note recorder at the edges of a pass: where a take starts, a
//! loop's wrap ends one pass and starts the next, an undo scraps the pass
//! in progress, and a stop hands the take on. The events themselves are
//! recorded as they arrive, in [`super::process`]; the hand-on is
//! [`super::takes`]'s.

use super::takes::TakeSender;
use super::*;

/// The notes a player struck in the count-in's last moments and still
/// holds: the take's first downbeat, led a hair early as a human leads
/// every downbeat. The count-in records nothing, so without these the
/// note would sound and then be missing from the take. Struck within the
/// same window the loop's wrap carries an early downbeat by
/// ([`RecordBuffer::ANTICIPATION`]), held until the take starts, they are
/// written on its first tick; one let go before then was a grace note
/// and is not. An array, not a `Vec`: the audio thread fills it.
#[derive(Default)]
pub(super) struct EarlyNotes {
    notes: [(u8, u8); RecordBuffer::MAX_ANTICIPATED],
    count: usize,
}

impl EarlyNotes {
    /// A live event during the count: a note-on struck within the window
    /// joins (once per key), and any note's release lets it go.
    pub(super) fn hear(&mut self, status: u8, note: u8, velocity: u8, in_window: bool) {
        let held = &mut self.notes[..self.count];
        let at = held.iter().position(|&(n, _)| n == note);
        let on = status & 0xF0 == 0x90 && velocity > 0;
        let off = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && velocity == 0);
        match at {
            Some(i) if off => {
                self.notes.copy_within(i + 1..self.count, i);
                self.count -= 1;
            }
            None if on && in_window && self.count < self.notes.len() => {
                self.notes[self.count] = (note, velocity);
                self.count += 1;
            }
            _ => {}
        }
    }

    pub(super) fn clear(&mut self) {
        self.count = 0;
    }

    /// Write them at the take's first tick, and forget them.
    fn strike(&mut self, buf: &mut RecordBuffer, at: i64) {
        for &(note, velocity) in &self.notes[..self.count] {
            buf.record(at, 0x90, note, velocity);
        }
        self.count = 0;
    }
}

/// What one block tells the recorder.
pub(super) struct RecordEdges<'a> {
    /// The track is armed, listening, and the transport records.
    pub should_record: bool,
    pub looping: bool,
    pub loop_start: i64,
    pub loop_end: i64,
    /// Where the block starts.
    pub current_tick: i64,
    /// An undo asked to scrap the pass in progress.
    pub discard: bool,
    pub bars: &'a Arc<TempoMap>,
    pub retire: Option<&'a Sender<Retired>>,
}

/// The recorder's edges for one track and one block. O(1), but for a
/// hand-on's bounded walk of the take (see [`TakeSender::hand_on`]).
pub(super) fn record_edges(track: &mut AudioTrack, takes: &mut TakeSender, at: &RecordEdges<'_>) {
    // A recorder left with no list by a hand-on with no spare takes one
    // back the first block one has come home — every block, not only the
    // one recording starts on, so a pass is never recorded into nothing
    // for longer than the front end takes to send a list back.
    takes.refill(&mut track.record_buf);
    if at.should_record && !track.record_buf.has_list() {
        takes.starve(track.id);
    }

    if at.should_record && !track.was_recording {
        // Start recording at the loop start, not the current position,
        // so the clip spans the full loop region
        let rec_start = if at.looping { at.loop_start } else { at.current_tick };
        track.record_buf.start(rec_start);
        track.early.strike(&mut track.record_buf, rec_start);
    }

    // Detect loop wrap: current tick jumped backward means transport looped.
    if at.should_record && track.was_recording && at.looping
        && track.record_buf.is_active() && track.last_record_tick >= 0
        && at.current_tick < track.last_record_tick
    {
        // A downbeat played a hair early belongs to the pass it was
        // aimed at. Notes still held within a 32nd of the wrap come
        // out of this take and re-strike at the top of the next —
        // without this they commit as a stray sliver at the far
        // right of the previous bar.
        let window = RecordBuffer::ANTICIPATION;
        let end_rel = at.loop_end - track.record_buf.start_tick();
        let (anticipated, carried) = track.record_buf.take_anticipated(end_rel, window);
        if takes.can_hand_on() {
            takes.hand_on(track, at.loop_end, at.bars, at.retire);
            // Start new recording at loop start, not current_tick
            // (current_tick may be a few ticks past 0 due to buffer boundaries)
            track.record_buf.start(at.loop_start);
        } else {
            // No list to go on into: the pass is marked and the next one
            // recorded after it, to land as a take of its own.
            track.record_buf.carry_on(at.loop_end, at.loop_start);
        }
        for &(note, velocity) in anticipated.iter().take(carried) {
            track.record_buf.record(at.loop_start, 0x90, note, velocity);
        }
    }
    if at.should_record {
        track.last_record_tick = at.current_tick;
    }

    // ── A scrapped pass ──
    //
    // Undo, while the recorder is holding uncommitted notes. The
    // buffer restarts where a fresh pass would — loop start, or the
    // playhead when not looping — and stays active, so the player
    // replays the part without the transport so much as flinching.
    //
    // Before the stop-commit below on purpose: a discard racing a
    // stop must not have the stop commit the very notes the discard
    // was sent to remove. Emptied first, the stop then commits
    // nothing at all.
    if at.discard && track.was_recording && track.record_buf.is_active() {
        let rec_start = if at.looping { at.loop_start } else { at.current_tick };
        track.record_buf.start(rec_start);
    }

    // Commit when recording stops (user pressed stop)
    if !at.should_record && track.was_recording {
        takes.hand_on(track, at.current_tick, at.bars, at.retire);
    }
    track.was_recording = at.should_record;
}
