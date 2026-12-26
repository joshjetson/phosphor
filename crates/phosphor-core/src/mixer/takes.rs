//! A recorded pass, from the audio thread to the front end, without the
//! audio thread doing a commit's work.
//!
//! At the end of a pass — a loop's wrap, a stop, a panic — the audio thread
//! does only what is O(1) or allocation free: it swaps the recorder's list
//! for a spare one made in advance, copies the raw events into a second
//! spare, and sends the copy on a bounded channel as a [`RawTake`]. The
//! commit proper (pairing notes, resolving the pedal, sorting, snapping to
//! bars — [`commit_take`]) runs on the receiving thread, in
//! [`Takes::try_recv`], which hands back the [`ClipSnapshot`] the front end
//! has always received.
//!
//! **No gap at the wrap.** The raw list itself stays on the track as a clip
//! — its held notes released at its end and its events put in play order
//! where they lie ([`playable`]) — so the pass that just ended plays from
//! its first tick on the very next time round, before the front end has
//! even seen it. The front end's commit then replaces it, as every take
//! landing always has (the clip list rebuilt to match the screen), and the
//! raw list goes back to be freed off this thread.
//!
//! **Nothing lost.** A take the channel cannot take yet waits in a queue
//! made in advance and is sent on a later block. A loop pass that ends
//! with no spare list for the recorder to go on into is not ended at all:
//! the recorder carries on, and the two passes land as one take — layered,
//! as an overdub of the loop, never dropped. The front end sends a list
//! back for every one it receives, so in practice the spares never run
//! out.

use std::collections::VecDeque;

use crossbeam_channel::TrySendError;

use super::*;
use crate::clip::{commit_take, playable, ClipEvent, RecordBuffer};

/// How many recorded passes can wait on the channel for the front end.
const TAKE_ROOM: usize = 64;

/// How many more can wait on the audio thread when the channel is full,
/// in a queue made in advance. Past it the queue grows — an allocation on
/// the audio thread, chosen over losing a recording, and only after the
/// front end has failed to read for a hundred and twenty-eight passes.
const UNSENT_ROOM: usize = 64;

/// Spare lists made with the channel: enough for two tracks to end a pass
/// on the same wrap before the front end has sent any back.
const FIRST_SPARES: usize = 4;

/// The most spare lists the audio thread keeps; more go back to be freed.
const SPARE_ROOM: usize = 32;

/// A recorded pass, raw, on its way to be committed.
pub struct RawTake {
    pub track_id: usize,
    /// Where the engine put the pass on the track — the index its snapshot
    /// names.
    pub clip_index: usize,
    pub start_tick: i64,
    pub end_tick: i64,
    /// As recorded: ticks from `start_tick`, in the order they arrived.
    pub events: Vec<ClipEvent>,
    /// The song's bars, for the commit's snap.
    pub bars: Arc<TempoMap>,
    /// Whether the engine is playing the pass from its raw list until the
    /// commit replaces it — which means one more list to send back.
    pub played: bool,
}

/// The audio thread's end: recorded passes out, spare lists in.
pub struct TakeSender {
    takes: Sender<RawTake>,
    spares: Receiver<Vec<ClipEvent>>,
    pool: Vec<Vec<ClipEvent>>,
    unsent: VecDeque<RawTake>,
}

/// The front end's end: what it receives is a committed take.
pub struct Takes {
    takes: Receiver<RawTake>,
    spares: Sender<Vec<ClipEvent>>,
}

/// The channel recorded passes travel on (audio → UI), with the spare
/// lists made for the audio thread to record into. Called off the audio
/// thread: it allocates.
pub fn clip_snapshot_channel() -> (TakeSender, Takes) {
    take_channel(TAKE_ROOM)
}

/// [`clip_snapshot_channel`] with room for `room` waiting passes.
pub(crate) fn take_channel(room: usize) -> (TakeSender, Takes) {
    let (take_tx, take_rx) = crossbeam_channel::bounded(room);
    let (spare_tx, spare_rx) = crossbeam_channel::bounded(SPARE_ROOM);
    let mut pool = Vec::with_capacity(SPARE_ROOM);
    pool.extend((0..FIRST_SPARES).map(|_| spare()));
    let sender = TakeSender { takes: take_tx, spares: spare_rx, pool, unsent: VecDeque::with_capacity(UNSENT_ROOM) };
    (sender, Takes { takes: take_rx, spares: spare_tx })
}

/// An empty list with a whole take's room.
fn spare() -> Vec<ClipEvent> {
    Vec::with_capacity(RecordBuffer::CAPACITY)
}

impl TakeSender {
    /// Once a block, before the tracks record: the spare lists sent back
    /// taken in, and any pass still waiting sent on. Bounded by the two
    /// queues' rooms; allocation free.
    pub(super) fn service(&mut self, retire: Option<&Sender<Retired>>) {
        while let Ok(spare) = self.spares.try_recv() {
            if self.pool.len() < self.pool.capacity() && spare.capacity() >= RecordBuffer::CAPACITY {
                self.pool.push(spare);
            } else {
                retire_to(retire, Retired::Events(spare));
            }
        }
        while let Some(take) = self.unsent.pop_front() {
            match self.takes.try_send(take) {
                Ok(()) => {}
                Err(TrySendError::Full(take)) => {
                    self.unsent.push_front(take);
                    break;
                }
                // Nobody is listening: freed off this thread, as anything
                // the mix is done with is.
                Err(TrySendError::Disconnected(take)) => retire_to(retire, Retired::Events(take.events)),
            }
        }
    }

    /// Whether a loop pass ending now can be handed on: there is a list
    /// for the recorder to go on into. When there is not, the pass is not
    /// ended — see the module's note on losing nothing.
    pub(super) fn can_hand_on(&self) -> bool {
        !self.pool.is_empty()
    }

    /// A recorder with no list after a take was handed on at a stop with
    /// nothing to replace it: given one now, if one has come back.
    pub(super) fn refill(&mut self, recorder: &mut RecordBuffer) {
        if !recorder.has_list() {
            if let Some(spare) = self.pool.pop() {
                recorder.adopt(spare);
            }
        }
    }

    /// End `track`'s take at `end_tick` and hand it on. The track keeps
    /// playing it from its raw list until the commit arrives. O(n) in the
    /// take's events at most — a copy, and the short sort in [`playable`] —
    /// and never an allocation, but past [`UNSENT_ROOM`] passes unread.
    pub(super) fn hand_on(&mut self, track: &mut AudioTrack, end_tick: i64, bars: &Arc<TempoMap>, retire: Option<&Sender<Retired>>) {
        let recorder = &mut track.record_buf;
        if recorder.is_empty() {
            recorder.discard();
            return;
        }
        // At a stop with no spare the recorder is left with no list, and
        // takes one back before it records again (see `refill`).
        let next = self.pool.pop().unwrap_or_default();
        let (start_tick, mut raw) = recorder.take_out(next);
        let length = (end_tick - start_tick).max(1);
        let clip_index = track.clips.len();
        // The copy that travels, made before the raw list is put in play
        // order: the commit pairs notes in the order they were played.
        // Only when the track has room for one more clip and a spare is
        // big enough: a list popped and not used would be freed here.
        let room = clip_index < track.clips.capacity() && self.pool.last().is_some_and(|c| c.capacity() >= raw.len());
        let copy = if room { self.pool.pop() } else { None };
        let played = copy.is_some();
        let events = match copy {
            Some(mut copy) => {
                copy.extend_from_slice(&raw);
                playable(&mut raw, length);
                track.clips.push(MidiClip { start_tick, length_ticks: length, events: raw, audio: None, edge_fades: true });
                copy
            }
            None => raw,
        };
        let take = RawTake { track_id: track.id, clip_index, start_tick, end_tick, events, bars: Arc::clone(bars), played };
        // Behind any that are waiting, so passes arrive in the order played.
        if self.unsent.is_empty() {
            match self.takes.try_send(take) {
                Ok(()) => {}
                Err(TrySendError::Full(take)) => self.unsent.push_back(take),
                Err(TrySendError::Disconnected(take)) => retire_to(retire, Retired::Events(take.events)),
            }
        } else {
            self.unsent.push_back(take);
        }
    }

    /// How many spare lists the audio thread holds.
    #[cfg(test)]
    pub(super) fn spares(&self) -> usize {
        self.pool.len()
    }

    /// How many passes wait on the audio thread for room on the channel.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.unsent.len()
    }
}

impl Takes {
    /// The next recorded pass, committed here: the snapshot the front end
    /// lands. The lists it came in are sent back for the next passes — the
    /// emptied one, and a new one in place of the one the engine is still
    /// playing from.
    pub fn try_recv(&self) -> Result<ClipSnapshot, crossbeam_channel::TryRecvError> {
        loop {
            let RawTake { track_id, clip_index, start_tick, end_tick, mut events, bars, played } = self.takes.try_recv()?;
            let clip = commit_take(start_tick, &mut events, end_tick, &bars);
            let _ = self.spares.try_send(events);
            if played {
                let _ = self.spares.try_send(spare());
            }
            if let Some(clip) = clip {
                return Ok(ClipSnapshot::from_clip(track_id, clip_index, &clip));
            }
        }
    }

    /// Every pass waiting, committed.
    pub fn try_iter(&self) -> impl Iterator<Item = ClipSnapshot> + '_ {
        std::iter::from_fn(|| self.try_recv().ok())
    }
}
