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
/// never before it was stamped. It is let creep up with the time between
/// messages, so a drifting backend clock is followed. A backend whose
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

    /// How fast the learned gap may creep up, in parts a million of the
    /// time between messages.
    const CREEP_PPM: i64 = 200;

    /// The time for a message the backend stamped `backend` that arrived
    /// at `arrival` (both in microseconds).
    pub fn stamp(&mut self, backend: u64, arrival: u64) -> u64 {
        let stuck = self.last.is_some_and(|(b, a)| backend < b || (backend == b && arrival > a + 5_000));
        // The gap may creep up with the time gone by — a few hundred parts
        // a million, more than any crystal drifts — so a backend clock
        // running slow is followed however few messages come.
        let creep = self.last.map_or(1, |(_, a)| (arrival.saturating_sub(a) as i64 * Self::CREEP_PPM / 1_000_000).max(1));
        self.last = Some((backend, arrival));
        let gap = arrival as i64 - backend as i64;
        let learned = self.gap.map_or(gap, |g| gap.min(g + creep));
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
            // Within what the gap may creep in the 100 ms gone by.
            let got = s.stamp(b, arrival);
            assert!(got.abs_diff(b + epoch + 300) <= 60, "{b}: {got}");
        }
        let mut none = Stamper::default();
        assert_eq!(none.stamp(0, 7_000_000), 7_000_000);
        assert_eq!(none.stamp(0, 7_020_833), 7_020_833);
        assert_eq!(none.stamp(0, 9_000_000), 9_000_000);
    }

    /// How a backend stamps a message sent at `t`, the `i`th.
    type Backend = Box<dyn Fn(f64, usize) -> u64>;

    /// A cheap repeatable noise in 0..1.
    fn uniform(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A clock's ticks every 20.8 ms, sent at `t`, stamped `backend(t, i)`
    /// by the driver and handed to the callback `late(i)` after: the worst
    /// error in milliseconds once settled, and how many came out as the
    /// arrival itself.
    fn stamped(backend: impl Fn(f64, usize) -> u64, late: impl Fn(usize, &mut u64) -> f64, n: usize) -> (f64, usize) {
        let (mut s, mut seed, mut worst, mut arrivals, mut last) = (Stamper::default(), 1u64, 0.0f64, 0, 0u64);
        for i in 0..n {
            let t = 10_000_000.0 + i as f64 * 20_833.333;
            let arrival = ((t + late(i, &mut seed)) as u64).max(last);
            last = arrival;
            let got = s.stamp(backend(t, i), arrival);
            arrivals += usize::from(got == arrival);
            if i > 50 {
                worst = worst.max((got as f64 - t).abs() / 1000.0);
            }
        }
        (worst, arrivals)
    }

    /// Backends as they come: good, stamping nothing, running back, in
    /// whole milliseconds, a tenth of a per mille slow or fast, jumping
    /// once, stamping ahead, and a callback that held three ticks back.
    /// The stamps stay within the callback's own lateness or better.
    #[test]
    fn the_stamps_hold_against_every_kind_of_backend() {
        let epoch = 5_000_000_000.0;
        let callback = |_: usize, seed: &mut u64| 300.0 + uniform(seed) * 3000.0;
        let cases: Vec<(&str, Backend, usize, f64)> = vec![
            // The cable's own 0.3 ms is in every error: no one can know it.
            ("good", Box::new(move |t, _| (t + epoch) as u64), 20_000, 1.0),
            ("stamps nothing", Box::new(|_, _| 0), 2000, 3.5),
            ("back every 100", Box::new(move |t, i| if i % 100 == 0 { (t + epoch - 50_000.0) as u64 } else { (t + epoch) as u64 }), 5000, 3.5),
            ("whole ms", Box::new(move |t, _| (((t + epoch) / 1000.0).floor() * 1000.0) as u64), 5000, 1.5),
            ("100 ppm slow", Box::new(move |t, _| ((t + epoch) * (1.0 - 100e-6)) as u64), 50_000, 1.0),
            ("100 ppm fast", Box::new(move |t, _| ((t + epoch) * (1.0 + 100e-6)) as u64), 50_000, 1.0),
            ("jumps +180 ms", Box::new(move |t, i| if i >= 1000 { (t + epoch + 180_000.0) as u64 } else { (t + epoch) as u64 }), 3000, 1.0),
            ("jumps -180 ms", Box::new(move |t, i| if i >= 1000 { (t + epoch - 180_000.0) as u64 } else { (t + epoch) as u64 }), 3000, 1.0),
            ("stamps 30 ms ahead", Box::new(move |t, _| (t + epoch + 30_000.0) as u64), 3000, 1.0),
        ];
        for (name, backend, n, bound) in cases {
            let (worst, arrivals) = stamped(backend, callback, n);
            eprintln!("{name}: worst {worst:.2} ms, {arrivals}/{n} as arrival");
            assert!(worst < bound, "{name}: {worst:.2} ms");
        }
        // Three ticks held back 60 ms by a busy callback keep their own times.
        let (worst, _) = stamped(
            move |t, _| (t + epoch) as u64,
            |i, seed| if (1000..1003).contains(&i) { 62_500.0 - (i - 1000) as f64 * 20_833.0 } else { 300.0 + uniform(seed) * 3000.0 },
            3000,
        );
        assert!(worst < 1.0, "held ticks: {worst:.2} ms");
    }

    #[test]
    fn the_clock_only_moves_forward() {
        init();
        let a = now_micros();
        let b = now_micros();
        assert!(b >= a);
    }
}
