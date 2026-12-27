//! A clip's notes in the order they start, for the readers that ask "what
//! sounds between here and there" every frame — the roll's lit keys, the
//! live lanes beside it.
//!
//! A clip keeps its notes in whatever order they were made, so asking that
//! of the notes themselves is a walk over every one of them. This is their
//! places sorted by start, and the longest note among them, so a window is
//! two binary searches and the notes inside it: a note that sounds in
//! `from..to` started before `to` and no earlier than `from` less the
//! longest note.

use std::cell::{Cell, RefCell};

use phosphor_core::clip::NoteSnapshot;

use super::{Clip, NavState};

/// The places of a clip's notes, by start.
#[derive(Debug, Clone, Default)]
pub struct NoteOrder {
    order: Vec<u32>,
    longest: i64,
}

impl NoteOrder {
    /// Sort `notes` afresh, keeping the room the last sort used.
    pub fn rebuild(&mut self, notes: &[NoteSnapshot]) {
        self.order.clear();
        self.order.extend(0..notes.len() as u32);
        self.order.sort_by_key(|&i| notes[i as usize].start_tick);
        self.longest = notes.iter().map(|n| n.duration_ticks).max().unwrap_or(0);
    }

    /// The places of the notes of `notes` — the ones this was built from —
    /// that sound at some point in `from..to`, earliest first.
    pub fn sounding_in<'a>(
        &'a self,
        notes: &'a [NoteSnapshot],
        from: i64,
        to: i64,
    ) -> impl Iterator<Item = usize> + 'a {
        let start = |i: &u32| notes.get(*i as usize).map_or(i64::MAX, |n| n.start_tick);
        let first = self.order.partition_point(|i| start(i) < from.saturating_sub(self.longest));
        let last = self.order.partition_point(|i| start(i) < to).max(first);
        self.order[first..last]
            .iter()
            .map(|&i| i as usize)
            .filter(move |&i| notes.get(i).is_some_and(|n| n.start_tick + n.duration_ticks > from))
    }
}

// ── The orders, cached ──

/// Which clip, as it stands, an order was sorted for: the clip's place in
/// memory, its notes' buffer and count, and the song's edit id, which moves
/// with every edit, undo and redo — so a note moved, added or taken away
/// sorts again, and a frame with nothing changed sorts nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    clip: usize,
    notes: usize,
    len: usize,
    edit: u64,
}

/// Enough orders for every clip the screen reads in a frame — the live
/// lanes' window, the roll, the transport's sounding notes, and on full
/// motion the clip under the playhead on each track row shown, which a
/// 200-row terminal makes sixty-odd — with room over, so a frame that
/// changes nothing sorts nothing. A few dozen small lists of indices.
const KEPT: usize = 96;

thread_local! {
    static ORDERS: RefCell<Vec<(Key, NoteOrder)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<usize> = const { Cell::new(0) };
    /// How many sorts this thread has done: a test proves frames that
    /// change nothing sort nothing.
    static SORTS: Cell<usize> = const { Cell::new(0) };
    /// How many times the history has been cleared on this thread.
    static CLEARED: Cell<u64> = const { Cell::new(0) };
}

/// Forget every order this thread keeps: the song's history was cleared —
/// a song opened, a MIDI file imported — and with it the edit ids the
/// orders are keyed by, so a new song's clip in an old one's memory with
/// as many notes would otherwise read the old notes' order.
pub fn forget_orders() {
    ORDERS.with(|cell| cell.borrow_mut().clear());
    CLEARED.with(|n| n.set(n.get() + 1));
}

/// How many times the song's history has been cleared on this thread:
/// for other pictures kept by the edit id — the roll's overview strip — to
/// key by too, for the reason [`forget_orders`] gives.
#[must_use]
pub fn history_cleared() -> u64 {
    CLEARED.with(Cell::get)
}

/// Sorts done on this thread so far.
#[must_use]
pub fn sorts_made() -> usize {
    SORTS.with(Cell::get)
}

/// `f` with `clip`'s notes in start order — sorted when the clip has
/// changed since it was last asked about, else as it was. The screen's
/// thread is the only one that asks, so the cache is that thread's. Found
/// by a scan of the kept keys: four words each, at most [`KEPT`] — a few
/// thousand comparisons on the busiest frame, cheaper than any hashing.
pub fn with_order<R>(nav: &NavState, clip: &Clip, f: impl FnOnce(&NoteOrder) -> R) -> R {
    let key = Key {
        clip: std::ptr::from_ref(clip) as usize,
        notes: clip.notes.as_ptr() as usize,
        len: clip.notes.len(),
        edit: nav.undo_stack.edit_id(),
    };
    ORDERS.with(|cell| {
        let mut kept = cell.borrow_mut();
        let slot = match kept.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                let i = if kept.len() < KEPT {
                    kept.push((key, NoteOrder::default()));
                    kept.len() - 1
                } else {
                    // The oldest goes, round the ring.
                    NEXT.with(|n| {
                        let i = n.get() % KEPT;
                        n.set(i + 1);
                        i
                    })
                };
                kept[i].0 = key;
                kept[i].1.rebuild(&clip.notes);
                SORTS.with(|n| n.set(n.get() + 1));
                i
            }
        };
        f(&kept[slot].1)
    })
}

/// The pitches `clip` is sounding at song tick `tick`, a bit a note: its
/// unmuted notes under that place, round the loop on a looped clip, found
/// by the window search. The roll's lit keys and the transport's sounding
/// notes read this one answer.
#[must_use]
pub fn sounding_bits(nav: &NavState, clip: &Clip, tick: i64) -> u128 {
    let Some(at) = clip.content_position(tick) else { return 0 };
    with_order(nav, clip, |order| {
        order
            .sounding_in(&clip.notes, at, at + 1)
            .map(|i| &clip.notes[i])
            .filter(|n| !n.muted)
            .fold(0, |bits, n| bits | 1u128 << (n.note & 0x7F))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: i64, len: i64) -> NoteSnapshot {
        NoteSnapshot::new(60, 100, start, len)
    }

    /// The window finds exactly the notes a walk over every note would —
    /// long ones that began well before it too — and nothing past its end.
    #[test]
    fn a_window_finds_what_a_walk_would() {
        let notes: Vec<NoteSnapshot> =
            [(900, 10), (0, 2000), (500, 100), (100, 50), (1000, 1), (999, 2), (450, 60)]
                .iter()
                .map(|&(s, l)| note(s, l))
                .collect();
        let mut order = NoteOrder::default();
        order.rebuild(&notes);
        for (from, to) in [(0, 1), (490, 510), (999, 1000), (1000, 1001), (1001, 5000), (-50, 0), (120, 460)] {
            let mut got: Vec<usize> = order.sounding_in(&notes, from, to).collect();
            got.sort_unstable();
            let want: Vec<usize> = (0..notes.len())
                .filter(|&i| notes[i].start_tick < to && notes[i].start_tick + notes[i].duration_ticks > from)
                .collect();
            assert_eq!(got, want, "window {from}..{to}");
        }
    }

    /// Ten thousand notes, a window of a bar: the search looks at the notes
    /// near the window, not at the clip.
    #[test]
    fn a_window_looks_only_near_itself() {
        let notes: Vec<NoteSnapshot> = (0..10_000).rev().map(|i| note(i * 240, 240)).collect();
        let mut order = NoteOrder::default();
        order.rebuild(&notes);
        let first = order.order.partition_point(|&i| notes[i as usize].start_tick < 480_000 - order.longest);
        let last = order.order.partition_point(|&i| notes[i as usize].start_tick < 480_000 + 3840);
        assert!(last - first <= 18, "looked at {} notes", last - first);
        assert_eq!(order.sounding_in(&notes, 480_000, 483_840).count(), 16);
    }
}
