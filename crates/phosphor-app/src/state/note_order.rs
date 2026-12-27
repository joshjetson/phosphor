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

use phosphor_core::clip::NoteSnapshot;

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
