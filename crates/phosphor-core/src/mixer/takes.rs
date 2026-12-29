//! A recorded pass, from the audio thread to the front end, without the
//! audio thread doing a commit's work.
//!
//! At the end of a pass — a loop's wrap, a stop, a panic — the audio thread
//! does only what is O(1) or a bounded walk of the take with nothing
//! allocated: it swaps the recorder's list for a spare one made in advance,
//! copies the raw events into a second spare, and sends the copy on a
//! bounded channel as a [`RawTake`]. The commit proper (pairing notes,
//! resolving the pedal, sorting, snapping to bars — [`commit_passes`]) runs
//! on the receiving thread, in [`Takes::try_recv`], which hands back the
//! [`ClipSnapshot`]s the front end has always received.
//!
//! **No gap at the wrap.** The raw list itself stays on the track as a clip
//! — its held notes released at its end and its events put in play order
//! where they lie ([`playable`]) — so the pass that just ended plays from
//! its first tick on the very next time round, before the front end has
//! even seen it. The front end's commit then replaces it, as every take
//! landing always has (the clip list rebuilt to match the screen), and the
//! raw list goes back to be freed off this thread.
//!
//! **Nothing lost.** Every track brings two spare lists with it, and a
//! take is only played from its raw list while a spare stays in hand for
//! every track, so stopping every recording track at once still leaves
//! each recorder a list to go on into. A recorder that is left without one
//! takes one back on the very next block one has come home. A take the
//! channel cannot take yet waits in a queue made in advance and is sent on
//! a later block. A loop pass that ends with no spare list is not handed
//! on: the recorder marks where it ended and carries on into the next
//! ([`RecordBuffer::carry_on`]), and the front end lands the two as the
//! separate takes they are. If a recorder ever has to record with no list
//! at all, the front end is told, in words, rather than the take going
//! missing unannounced ([`Takes::starved`]).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};

use crossbeam_channel::TrySendError;

use super::*;
use crate::clip::{commit_passes, playable, ClipEvent, RecordBuffer};

/// How many recorded passes can wait on the channel for the front end.
const TAKE_ROOM: usize = 64;

/// How many more can wait on the audio thread when the channel is full,
/// in a queue made in advance. Past it the queue grows — an allocation on
/// the audio thread, chosen over losing a recording, and only after the
/// front end has failed to read for a hundred and twenty-eight passes.
const UNSENT_ROOM: usize = 64;

/// Spare lists made with the channel, before any track: enough for two
/// tracks to end a pass on the same wrap.
const FIRST_SPARES: usize = 4;

/// Spare lists each track brings: one for its recorder to go on into after
/// a hand-on, one for the copy that travels.
const SPARES_PER_TRACK: usize = 2;

/// How many lists coming home can wait on their channel.
const HOMECOMING_ROOM: usize = 256;

/// A recorded pass, raw, on its way to be committed.
pub struct RawTake {
    pub track_id: usize,
    /// Where the engine put the pass on the track — the index its snapshot
    /// names.
    pub clip_index: usize,
    pub start_tick: i64,
    pub end_tick: i64,
    /// As recorded: ticks from `start_tick`, in the order they arrived, with
    /// the marks of any pass the take carried on past.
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
    /// How many tracks can record: a spare is kept in hand for each.
    tracks: usize,
    /// A track that had to record with no list, plus one; zero for none.
    starved: Arc<AtomicUsize>,
}

/// The front end's end: what it receives is a committed take.
pub struct Takes {
    takes: Receiver<RawTake>,
    spares: Sender<Vec<ClipEvent>>,
    /// The passes of a take that carried on past some, committed and
    /// waiting their turn to be received.
    ready: RefCell<VecDeque<ClipSnapshot>>,
    starved: Arc<AtomicUsize>,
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
    let (spare_tx, spare_rx) = crossbeam_channel::bounded(HOMECOMING_ROOM);
    // Room in the pool for every track's spares, so installing a track
    // never grows it on the audio thread — past this many tracks it would,
    // once, as the track list would.
    let mut pool = Vec::with_capacity(FIRST_SPARES + SPARES_PER_TRACK * super::TRACK_CAPACITY);
    pool.extend((0..FIRST_SPARES).map(|_| spare()));
    let starved = Arc::new(AtomicUsize::new(0));
    let sender = TakeSender {
        takes: take_tx,
        spares: spare_rx,
        pool,
        unsent: VecDeque::with_capacity(UNSENT_ROOM),
        tracks: 0,
        starved: Arc::clone(&starved),
    };
    (sender, Takes { takes: take_rx, spares: spare_tx, ready: RefCell::new(VecDeque::new()), starved })
}

/// An empty list with a whole take's room.
fn spare() -> Vec<ClipEvent> {
    Vec::with_capacity(RecordBuffer::CAPACITY)
}

/// The spare lists a track that records notes brings: made with the track,
/// off the audio thread (see [`super::TrackShape`]).
pub(super) fn spares_for_a_track() -> Vec<Vec<ClipEvent>> {
    (0..SPARES_PER_TRACK).map(|_| spare()).collect()
}

impl TakeSender {
    /// A track that can record was installed: the spare lists it brought
    /// move into the pool. Moves only, into room made with the pool.
    pub(super) fn add_track(&mut self, track: &mut AudioTrack) {
        self.tracks += 1;
        self.pool.append(&mut track.take_spares);
    }

    /// A track that could record was removed. Its spares stay in the pool,
    /// where the next track added will find room for its own.
    pub(super) fn remove_track(&mut self) {
        self.tracks = self.tracks.saturating_sub(1);
    }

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
    /// for the recorder to go on into. When there is not, the pass is
    /// marked and carried on — see [`RecordBuffer::carry_on`].
    pub(super) fn can_hand_on(&self) -> bool {
        !self.pool.is_empty()
    }

    /// A recorder left with no list, given one if one has come home. Called
    /// every block before recording: O(1).
    pub(super) fn refill(&mut self, recorder: &mut RecordBuffer) {
        if !recorder.has_list() {
            if let Some(spare) = self.pool.pop() {
                recorder.adopt(spare);
            }
        }
    }

    /// Track `track_id` is recording with no list to record into: the front
    /// end is told, so the player knows. One store.
    pub(super) fn starve(&self, track_id: usize) {
        self.starved.store(track_id + 1, Ordering::Relaxed);
    }

    /// End `track`'s take at `end_tick` and hand it on. The track keeps
    /// playing it from its raw list until the commit arrives. A copy and a
    /// bounded sort (see [`playable`]) at most, never an allocation but
    /// past [`UNSENT_ROOM`] passes unread.
    pub(super) fn hand_on(&mut self, track: &mut AudioTrack, end_tick: i64, bars: &Arc<TempoMap>, retire: Option<&Sender<Retired>>) {
        let recorder = &mut track.record_buf;
        if recorder.is_empty() {
            recorder.discard();
            return;
        }
        // Only with no spare at all is the recorder left with no list, and
        // it takes one back the first block one comes home (`refill`).
        let next = self.pool.pop().unwrap_or_default();
        let (start_tick, mut raw) = recorder.take_out(next);
        let clip_index = track.clips.len();
        // The copy that travels, made before the raw list is put in play
        // order: the commit pairs notes in the order they were played. Taken
        // only with a spare still in hand for every track — every recorder
        // must have a list to go on into before any take is played early —
        // and only when it fits: a list popped and not used would be freed
        // here.
        let room = clip_index < track.clips.capacity()
            && self.pool.len() > self.tracks
            && self.pool.last().is_some_and(|c| c.capacity() >= raw.len());
        let copy = if room { self.pool.pop() } else { None };
        let (events, played) = match copy {
            Some(mut copy) => {
                copy.extend_from_slice(&raw);
                match playable(&mut raw, start_tick, end_tick, bars) {
                    Some(from) => {
                        let length = (end_tick - from).max(1);
                        track.clips.push(MidiClip { start_tick: from, length_ticks: length, events: raw, audio: None, edge_fades: true, run: None });
                        (copy, true)
                    }
                    // Too far out of order to sort in the time a block has:
                    // not played early, and its list back in the pool.
                    None => {
                        raw.clear();
                        self.pool.push(raw);
                        (copy, false)
                    }
                }
            }
            None => (raw, false),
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
    /// lands. A take that carried on past some passes gives one snapshot a
    /// pass, in the order played, each its own undo step. The lists it came
    /// in are sent back for the next passes — the emptied one, and a new
    /// one in place of the one the engine is still playing from.
    pub fn try_recv(&self) -> Result<ClipSnapshot, crossbeam_channel::TryRecvError> {
        loop {
            if let Some(snap) = self.ready.borrow_mut().pop_front() {
                return Ok(snap);
            }
            let RawTake { track_id, clip_index, start_tick, end_tick, mut events, bars, played } = self.takes.try_recv()?;
            let clips = commit_passes(start_tick, &mut events, end_tick, &bars);
            let _ = self.spares.try_send(events);
            if played {
                let _ = self.spares.try_send(spare());
            }
            let last = clips.len().saturating_sub(1);
            let mut ready = self.ready.borrow_mut();
            for (i, clip) in clips.iter().enumerate() {
                // Only the last pass is what the engine is playing early.
                let snap = ClipSnapshot { played: played && i == last, ..ClipSnapshot::from_clip(track_id, clip_index, clip) };
                ready.push_back(snap);
            }
        }
    }

    /// Every pass waiting, committed.
    pub fn try_iter(&self) -> impl Iterator<Item = ClipSnapshot> + '_ {
        std::iter::from_fn(|| self.try_recv().ok())
    }

    /// The track (by mixer id) that last had to record with no room, once:
    /// what the front end says out loud.
    pub fn starved(&self) -> Option<usize> {
        self.starved.swap(0, Ordering::Relaxed).checked_sub(1)
    }
}
