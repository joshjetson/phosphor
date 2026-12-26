//! Polyphonic key pressure, kept on the note it was played into.
//!
//! A key's pressure (MIDI `0xAn`) means nothing without the note it presses:
//! an instrument needs that note's voice to give it to. So a clip keeps it
//! *on the note*, as points in ticks from the note's start — the way Bitwig
//! and Logic keep a note's expression — and every edit that moves, copies,
//! transposes, quantizes or deletes a note carries its pressure with no
//! code of its own. A note moved to another key takes its pressure there;
//! a note deleted takes its pressure with it.
//!
//! Points an edit leaves outside the note — a shortened end, a trimmed
//! front — are kept, not cut, so lengthening the note brings them back, as
//! a clip's hidden notes come back. Only the points inside the note play,
//! and the last one at or before its start is heard at its start: a note
//! trimmed or chased from the front begins at the pressure it had there.
//!
//! On the way to the audio thread, and in a file, pressure is ordinary
//! `0xA0` events, sorted after the note-on of their tick (see
//! [`crate::clip::same_tick_order`]); [`attach`] turns such events back
//! into points on their notes.

use std::sync::Arc;

use crate::clip::{ClipEvent, NoteSnapshot};

/// One point of a note's pressure: ticks from the note's start, and the
/// pressure, `0..=127`.
pub type PressurePoint = (i64, u8);

/// A note's pressure: its points in order, or none. Behind an [`Arc`] so a
/// note stays cheap to clone through every edit and undo step that copies
/// it; a note that was never pressed holds nothing at all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotePressure(Option<Arc<[PressurePoint]>>);

impl NotePressure {
    /// No pressure: every note a player draws, and every note before poly
    /// pressure was kept.
    pub const NONE: Self = Self(None);

    /// Pressure from points in any order. Two points on one tick are one:
    /// the later word wins, as a controller that moved twice in one block
    /// is at its final value.
    #[must_use]
    pub fn from_points(mut points: Vec<PressurePoint>) -> Self {
        if points.is_empty() {
            return Self::NONE;
        }
        // Stable, then reversed into the dedup so the last word on a tick
        // is the one kept.
        points.sort_by_key(|p| p.0);
        points.reverse();
        points.dedup_by_key(|p| p.0);
        points.reverse();
        for p in &mut points {
            p.1 &= 0x7F;
        }
        Self(Some(points.into()))
    }

    /// The points, in order of their ticks.
    #[must_use]
    pub fn points(&self) -> &[PressurePoint] {
        self.0.as_deref().unwrap_or(&[])
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points().is_empty()
    }

    /// The same pressure with every point `by` ticks further from the
    /// note's start — what a front edge moved by `-by` needs so each point
    /// stays where it was in time.
    #[must_use]
    pub fn shifted(&self, by: i64) -> Self {
        if by == 0 || self.is_empty() {
            return self.clone();
        }
        Self::from_points(self.points().iter().map(|&(t, v)| (t + by, v)).collect())
    }

    /// The pressure in force `offset` ticks into the note: the last point
    /// at or before it.
    #[must_use]
    pub fn value_at(&self, offset: i64) -> Option<u8> {
        let points = self.points();
        let after = points.partition_point(|p| p.0 <= offset);
        after.checked_sub(1).map(|i| points[i].1)
    }

    /// The points within `[from, to)` taken out. Returns whether any went.
    pub fn clear(&mut self, from: i64, to: i64) -> bool {
        let kept: Vec<PressurePoint> = self.points().iter().copied().filter(|p| !(from..to).contains(&p.0)).collect();
        let changed = kept.len() != self.points().len();
        *self = Self::from_points(kept);
        changed
    }

    /// The points within `[from, to)` replaced by one, `value` at `at`.
    pub fn set(&mut self, from: i64, to: i64, at: i64, value: u8) {
        self.clear(from, to);
        let mut points = self.points().to_vec();
        points.push((at, value));
        *self = Self::from_points(points);
    }

    /// The `0xA0` events of a note on `key` struck at `start` and let go at
    /// `off`: the pressure in force at the start, then every point inside
    /// the note. Nothing is made up at the release — a keyboard sends what
    /// the hand did, and an instrument starts each voice's pressure afresh
    /// at its strike.
    pub fn events(&self, key: u8, start: i64, off: i64) -> impl Iterator<Item = ClipEvent> + '_ {
        let points = self.points();
        // The points before the start are heard as one, at the start.
        let inside = points.partition_point(|p| p.0 <= 0);
        let held = inside.checked_sub(1).map(|i| (0, points[i].1));
        held.into_iter()
            .chain(points[inside..].iter().copied())
            .take_while(move |&(t, _)| start + t < off)
            .map(move |(t, v)| ClipEvent::new(start + t, 0xA0, key, v))
    }
}

/// The notes of one clip by key and start, to find the note a key's
/// pressure at a tick belongs to.
pub struct KeySpans {
    /// `(key, start, end, index)` sorted by key, then start.
    spans: Vec<(u8, i64, i64, usize)>,
}

impl KeySpans {
    /// The notes `(key, start, end)`, each known by its place in the list.
    #[must_use]
    pub fn new(notes: impl Iterator<Item = (u8, i64, i64)>) -> Self {
        let mut spans: Vec<_> = notes.enumerate().map(|(i, (k, s, e))| (k, s, e, i)).collect();
        spans.sort_by_key(|s| (s.0, s.1));
        Self { spans }
    }

    /// The note `key`'s pressure at `tick` belongs to: the latest struck
    /// at or before it that is still sounding. `None` when the key is up —
    /// pressure with no note under it presses nothing and is not kept.
    ///
    /// A binary search, then a short walk back: only a note of the same key
    /// nested inside a longer one makes the walk take more than a step, and
    /// eight deep is past anything a hand or a file does.
    #[must_use]
    pub fn owner(&self, key: u8, tick: i64) -> Option<usize> {
        let after = self.spans.partition_point(|s| (s.0, s.1) <= (key, tick));
        self.spans[..after]
            .iter()
            .rev()
            .take_while(|s| s.0 == key)
            .take(8)
            .find(|s| tick < s.2)
            .map(|s| s.3)
    }
}

/// Give each `0xA0` event of `pressure` to the note on its key sounding at
/// its tick, as points on that note. Ticks are on the notes' ruler. An
/// event with no note under it is dropped.
pub fn attach<'a>(notes: &mut [NoteSnapshot], pressure: impl Iterator<Item = &'a ClipEvent>) {
    let spans = KeySpans::new(notes.iter().map(|n| (n.note, n.start_tick, n.end_tick())));
    let mut points: Vec<Vec<PressurePoint>> = vec![Vec::new(); notes.len()];
    for e in pressure.filter(|e| crate::clip::is_key_pressure(e.status)) {
        if let Some(i) = spans.owner(e.data1 & 0x7F, e.tick) {
            points[i].push((e.tick - notes[i].start_tick, e.data2));
        }
    }
    for (note, mut new) in notes.iter_mut().zip(points) {
        if new.is_empty() {
            continue;
        }
        let mut all = note.pressure.points().to_vec();
        all.append(&mut new);
        note.pressure = NotePressure::from_points(all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(points: &[PressurePoint]) -> NotePressure {
        NotePressure::from_points(points.to_vec())
    }

    #[test]
    fn the_last_word_on_a_tick_wins_and_points_sort() {
        let p = pressed(&[(30, 1), (10, 2), (30, 3)]);
        assert_eq!(p.points(), &[(10, 2), (30, 3)]);
        assert!(NotePressure::from_points(Vec::new()).is_empty());
    }

    /// Only the points inside the note play; the last one at or before its
    /// start is heard at its start.
    #[test]
    fn a_note_plays_the_points_inside_it_from_the_one_in_force() {
        let p = pressed(&[(-40, 9), (-10, 20), (0, 30), (50, 40), (100, 50)]);
        let ev: Vec<_> = p.events(60, 1000, 1100).map(|e| (e.tick, e.status, e.data1, e.data2)).collect();
        assert_eq!(ev, vec![(1000, 0xA0, 60, 30), (1050, 0xA0, 60, 40)]);
        // Trimmed from the front: the pressure there comes with it.
        let trimmed = pressed(&[(-40, 9), (-10, 20), (50, 40)]);
        let ev: Vec<_> = trimmed.events(60, 0, 100).map(|e| (e.tick, e.data2)).collect();
        assert_eq!(ev, vec![(0, 20), (50, 40)]);
    }

    #[test]
    fn pressure_goes_to_the_note_sounding_on_its_key() {
        let mut notes = vec![
            NoteSnapshot::new(60, 100, 0, 100),
            NoteSnapshot::new(64, 100, 0, 100),
            NoteSnapshot::new(60, 100, 200, 100),
        ];
        let events = [
            ClipEvent::new(0, 0xA0, 60, 10),   // C4's first note, at its strike
            ClipEvent::new(50, 0xA0, 64, 20),  // E4
            ClipEvent::new(150, 0xA0, 60, 30), // between C4's notes: no note
            ClipEvent::new(250, 0xA0, 60, 40), // C4's second note
            ClipEvent::new(250, 0xB0, 1, 99),  // not pressure
        ];
        attach(&mut notes, events.iter());
        assert_eq!(notes[0].pressure.points(), &[(0, 10)]);
        assert_eq!(notes[1].pressure.points(), &[(50, 20)]);
        assert_eq!(notes[2].pressure.points(), &[(50, 40)]);
    }

    #[test]
    fn a_shift_keeps_every_point_where_it_was_in_time() {
        let p = pressed(&[(0, 1), (40, 2)]);
        assert_eq!(p.shifted(-20).points(), &[(-20, 1), (20, 2)]);
        assert_eq!(p.value_at(39), Some(1));
        assert_eq!(p.value_at(-1), None);
    }
}
