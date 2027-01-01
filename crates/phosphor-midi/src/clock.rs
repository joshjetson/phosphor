//! One monotonic clock for MIDI arrival times.
//!
//! Messages are stamped at receipt and aged on the audio thread, and both
//! sides must read the same clock for the arithmetic to mean anything.
//! midir's own timestamps come from a backend-specific epoch that nothing
//! else in the process can reproduce, so they are discarded in favour of
//! this one.

use std::sync::OnceLock;
use std::time::Instant;

static ANCHOR: OnceLock<Instant> = OnceLock::new();

/// Pin the anchor. Called once at startup, before the audio stream exists,
/// so that `now_micros` on the audio thread is a plain read with no
/// first-call initialisation race to wait on.
pub fn init() {
    let _ = ANCHOR.get_or_init(Instant::now);
}

/// Microseconds since the anchor. Monotonic, lock-free after `init`.
pub fn now_micros() -> u64 {
    ANCHOR.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Stamps a connection's messages with the time the system's MIDI driver
/// gave them, moved onto this clock.
///
/// A callback that reads the clock as it runs stamps every message of a
/// packet with one time, and every message a busy moment held back with
/// the moment it was let go; the driver's own stamp keeps them apart. Its
/// epoch is the backend's own, so the gap between the two clocks is
/// learned: the smallest ever seen, since a message can arrive late but
/// never before it was stamped. It is let creep up by a microsecond a
/// message, so a drifting backend clock is followed. A backend whose
/// stamps stand still or run back while messages keep arriving — one that
/// stamps nothing — and a stamp more than [`Stamper::TRUST_US`] from its
/// arrival give way to the arrival, which is what every message was
/// stamped with before.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stamper {
    /// Arrival less the backend's stamp, at its smallest.
    gap: Option<i64>,
    /// The last message's backend stamp and arrival.
    last: Option<(u64, u64)>,
}

impl Stamper {
    /// How far the driver's stamp, moved onto this clock, may be from the
    /// arrival and still be believed: a driver may hold messages back a
    /// while, but not this long.
    pub const TRUST_US: i64 = 250_000;

    /// The time for a message the backend stamped `backend` that arrived
    /// at `arrival` (both in microseconds).
    pub fn stamp(&mut self, backend: u64, arrival: u64) -> u64 {
        let stuck = self.last.is_some_and(|(b, a)| backend < b || (backend == b && arrival > a + 5_000));
        self.last = Some((backend, arrival));
        let gap = arrival as i64 - backend as i64;
        let learned = self.gap.map_or(gap, |g| gap.min(g + 1));
        self.gap = Some(learned);
        let stamped = backend as i64 + learned;
        if stuck || (arrival as i64 - stamped).abs() > Self::TRUST_US {
            self.gap = Some(gap);
            return arrival;
        }
        stamped.clamp(0, arrival as i64) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A packet of three ticks, stamped by the driver 20.8 ms apart,
    /// arrives at once: they keep their own times, on this clock. A backend
    /// that stamps nothing falls back to the arrival.
    #[test]
    fn the_drivers_stamps_keep_a_packets_messages_apart() {
        let mut s = Stamper::default();
        // The backend's epoch is 5 s behind ours; transit 300 us.
        let epoch = 5_000_000;
        assert_eq!(s.stamp(1_000_000, 1_000_000 + epoch + 300), 1_000_000 + epoch + 300);
        let arrival = 1_100_000 + epoch + 300;
        for b in [1_058_334, 1_079_167, 1_100_000] {
            // Within the microsecond a message the gap may creep.
            let got = s.stamp(b, arrival);
            assert!(got.abs_diff(b + epoch + 300) <= 4, "{b}: {got}");
        }
        let mut none = Stamper::default();
        assert_eq!(none.stamp(0, 7_000_000), 7_000_000);
        assert_eq!(none.stamp(0, 7_020_833), 7_020_833);
        assert_eq!(none.stamp(0, 9_000_000), 9_000_000);
    }

    #[test]
    fn the_clock_only_moves_forward() {
        init();
        let a = now_micros();
        let b = now_micros();
        assert!(b >= a);
    }
}
