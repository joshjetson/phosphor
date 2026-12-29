//! The punch: recording kept inside the loop brace while the song plays
//! through it — Ableton's punch-in and punch-out, with the brace as the
//! range, the one range tool the song has.
//!
//! The front end throws the switch; the audio thread asks, once a block,
//! whether the block's first tick is inside the window. A note records
//! only inside it. A recording keeps sound a little past both edges — the
//! handle — so the take can crossfade with what it is punched into: the
//! listener hears the brace, the edit has room either side of it.

use super::{Transport, ORD};

/// How far past each edge of the punch an audio take keeps recording: a
/// bar of four beats. Room for the edge's crossfade, and for the player to
/// move the edge later without running out of take.
pub const PUNCH_HANDLE_TICKS: i64 = 4 * Transport::PPQ;

impl Transport {
    /// Punch on or off. Recording on with the punch on records inside the
    /// loop brace only.
    pub fn set_punch(&self, on: bool) {
        self.punch.store(on, ORD);
    }

    #[must_use]
    pub fn is_punching(&self) -> bool {
        self.punch.load(ORD)
    }

    /// The punch's `(in, out)` — the loop brace — or `None` with the punch
    /// off. Three atomic loads, for the audio thread once a block.
    #[must_use]
    pub fn punch_window(&self) -> Option<(i64, i64)> {
        self.is_punching().then(|| (self.loop_start(), self.loop_end()))
    }
}

/// Whether a recording reaches tick `at` through `window`, widened by
/// `handle` ticks at each end: always with no punch. Two comparisons.
#[inline]
#[must_use]
pub fn punch_reaches(window: Option<(i64, i64)>, at: i64, handle: i64) -> bool {
    window.is_none_or(|(start, end)| at >= start - handle && at < end + handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_punch_is_the_brace_and_off_is_everywhere() {
        let t = Transport::new(120.0);
        t.set_loop_range(3_840, 7_680);
        assert_eq!(t.punch_window(), None);
        assert!(punch_reaches(t.punch_window(), -50, 0), "with the punch off a note was refused");
        t.set_punch(true);
        let w = t.punch_window();
        assert_eq!(w, Some((3_840, 7_680)));
        assert!(!punch_reaches(w, 3_839, 0) && punch_reaches(w, 3_840, 0));
        assert!(punch_reaches(w, 7_679, 0) && !punch_reaches(w, 7_680, 0), "the out point recorded");
        assert!(punch_reaches(w, 3_840 - PUNCH_HANDLE_TICKS, PUNCH_HANDLE_TICKS), "the handle before is short");
        assert!(punch_reaches(w, 7_680 + PUNCH_HANDLE_TICKS - 1, PUNCH_HANDLE_TICKS));
        assert!(!punch_reaches(w, 7_680 + PUNCH_HANDLE_TICKS, PUNCH_HANDLE_TICKS));
    }
}
