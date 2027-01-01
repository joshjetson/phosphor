//! Synthetic masters: a clock at a known tempo, each tick moved by up to a
//! couple of milliseconds of jitter, and the follower read against the
//! truth. Every time is made up, so ten minutes of clock take a moment.

use super::follow::{Follower, Motion, Order};
use super::tick_clock::TickClock;
use super::{Heard, SONG_TICKS_PER_CLOCK};

/// A cheap repeatable noise in -1..1.
fn noise(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    // The top 31 bits, over half their range: -1 up to 1, centred.
    ((*seed >> 33) as f64 / (1u64 << 30) as f64) - 1.0
}

/// A master's clock: ticks due at a tempo that may change, each arriving
/// late by the cable's constant delay plus up to `jitter` either way.
struct Master {
    /// When the next tick is due, truly, in microseconds.
    due: f64,
    bpm: f64,
    jitter: f64,
    seed: u64,
    /// Ticks sent.
    sent: u64,
}

impl Master {
    fn new(bpm: f64, jitter: f64) -> Self {
        Self { due: 1_000_000.0, bpm, jitter, seed: 99, sent: 0 }
    }

    fn period(&self) -> f64 {
        60e6 / (self.bpm * 24.0)
    }

    /// The next tick: its true time and when it arrived.
    fn next(&mut self) -> (f64, u64) {
        let truth = self.due;
        let arrived = truth + 1_000.0 + noise(&mut self.seed) * self.jitter;
        self.due += self.period();
        self.sent += 1;
        (truth, arrived.max(0.0) as u64)
    }
}

/// `seconds` of ticks into `clock`; answers how long the tempo took to
/// lock to within `within` hundredths of a BPM and stay there, and the
/// worst error after.
fn lock(bpm: f64, jitter: f64, seconds: f64, within: u32) -> (f64, u32) {
    let mut master = Master::new(bpm, jitter);
    let mut clock = TickClock::default();
    let truth = (bpm * 100.0).round() as u32;
    let mut locked_at = None;
    let mut worst = 0;
    let start = master.due;
    while master.due - start < seconds * 1e6 {
        let (t, arrived) = master.next();
        clock.tick(arrived);
        let Some(c) = clock.centibpm() else { continue };
        let error = c.abs_diff(truth);
        match locked_at {
            None if error <= within => locked_at = Some(t - start),
            Some(_) if error > within => locked_at = None,
            Some(_) => worst = worst.max(error),
            None => {}
        }
    }
    (locked_at.unwrap_or(f64::INFINITY) / 1e6, worst)
}

/// A clock with ±2 ms of jitter — the worst a USB cable and a busy driver
/// give — locks its tempo to a tenth of a BPM within a few seconds, and
/// from there holds it for ten minutes: one decimal on the screen does not
/// wander.
#[test]
fn a_jittery_clock_locks_its_tempo_fast_and_holds_it() {
    for bpm in [60.0, 120.0, 174.0] {
        let (at, worst) = lock(bpm, 2_000.0, 600.0, 10);
        eprintln!("{bpm} bpm, ±2 ms: locked to 0.1 bpm in {at:.2} s, then within {:.2} bpm", f64::from(worst) / 100.0);
        assert!(at < 4.0, "{bpm} bpm took {at:.2} s to lock");
        assert!(worst <= 10, "{bpm} bpm wandered {worst} hundredths after locking");
    }
    let (at, worst) = lock(120.0, 0.0, 60.0, 1);
    assert!(at < 1.0 && worst <= 1, "a clean clock: {at:.2} s, {worst}");
}

/// The master's place between ticks, read at blocks every 5.3 ms, is
/// within a millisecond of the truth for ten minutes of jittery clock.
#[test]
fn the_masters_place_stays_within_a_millisecond_for_ten_minutes() {
    let mut master = Master::new(120.0, 2_000.0);
    let mut follower = Follower::default();
    follower.hear(Heard::Start, 0);
    let mut worst: f64 = 0.0;
    let mut sum = 0.0;
    let mut n = 0u64;
    let mut first_truth = None;
    let mut block = 0.0;
    let end = 600e6 + master.due;
    while master.due < end {
        let (truth, arrived) = master.next();
        let started = *first_truth.get_or_insert(truth);
        follower.hear(Heard::Tick, arrived);
        // Read the place every block until the next tick arrives. The
        // cable's constant millisecond is the one thing nobody can know:
        // it is taken off the truth.
        while block < master.due + 1_000.0 {
            block += 5_333.0;
            if truth - started < 10e6 {
                continue;
            }
            let Some(at) = follower.position_at(block) else { continue };
            let song_true = (block - 1_000.0 - started) / master.period() * SONG_TICKS_PER_CLOCK as f64;
            let ms = (at - song_true) / SONG_TICKS_PER_CLOCK as f64 * master.period() / 1_000.0;
            worst = worst.max(ms.abs());
            sum += ms * ms;
            n += 1;
        }
    }
    let rms = (sum / n as f64).sqrt();
    eprintln!("place over ten minutes, ±2 ms jitter: worst {worst:.3} ms, rms {rms:.3} ms");
    assert!(worst < 1.0, "the place was {worst:.3} ms out");
    assert!(rms < 0.3, "rms {rms:.3} ms");
}

/// The master's tempo jumps from 120 to 100: the loop follows within a
/// couple of seconds.
#[test]
fn a_tempo_change_is_followed() {
    let mut master = Master::new(120.0, 1_000.0);
    let mut clock = TickClock::default();
    for _ in 0..24 * 20 {
        clock.tick(master.next().1);
    }
    master.bpm = 100.0;
    let changed = master.due;
    let mut settled = None;
    while master.due - changed < 10e6 {
        let (t, arrived) = master.next();
        clock.tick(arrived);
        let close = clock.centibpm().is_some_and(|c| c.abs_diff(10_000) <= 10);
        match settled {
            None if close => settled = Some(t - changed),
            Some(_) if !close => settled = None,
            _ => {}
        }
    }
    let at = settled.expect("never settled") / 1e6;
    eprintln!("120 to 100 bpm: settled to 0.1 bpm in {at:.2} s");
    assert!(at < 4.0, "took {at:.2} s");
}

/// Two seconds without a tick: lost after a quarter of a second, and when
/// the ticks come back the ones missed are counted in, so the master's
/// place is where it would have been.
#[test]
fn a_dropout_is_lost_then_counted_back_in() {
    let mut master = Master::new(120.0, 1_000.0);
    let mut follower = Follower::default();
    follower.hear(Heard::Start, 0);
    let mut started = None;
    for _ in 0..24 * 8 {
        let (t, arrived) = master.next();
        started.get_or_insert(t);
        follower.hear(Heard::Tick, arrived);
    }
    let last = master.due;
    // The cable is out for two seconds.
    for _ in 0..96 {
        master.next();
    }
    assert!(!follower.clock.lost((last + 200_000.0) as u64), "lost too soon");
    assert!(follower.clock.lost((last + 300_000.0) as u64), "never lost");
    // While it is out, the place rides on at the last tempo.
    let riding = follower.position_at(last + 1e6).unwrap();
    let (t, arrived) = master.next();
    follower.hear(Heard::Tick, arrived);
    let song_true = |time: f64| (time - 1_000.0 - started.unwrap()) / master.period() * SONG_TICKS_PER_CLOCK as f64;
    assert!((riding - song_true(last + 1e6)).abs() < 8.0, "rode off by {} ticks", riding - song_true(last + 1e6));
    let back = follower.position_at(t + 1_000.0).unwrap();
    assert!((back - song_true(t + 1_000.0)).abs() < 4.0, "back {back}, true {}", song_true(t + 1_000.0));
    assert!(!follower.clock.lost(arrived));
}

/// Start, then ticks: the first is the downbeat. Stop holds the place a
/// tick on; a song position while stopped locates; Continue rolls from
/// there on its first tick; a song position while running relocates.
#[test]
fn start_stop_continue_and_the_song_position() {
    let mut f = Follower::default();
    let period = 20_833u64;
    let mut t = 1_000_000;
    // A clock running before the Start: a free clock, counting.
    for _ in 0..10 {
        assert_eq!(f.hear(Heard::Tick, t), None);
        t += period;
    }
    assert_eq!(f.motion(), Motion::Free);
    assert_eq!(f.hear(Heard::Start, t - 5_000), Some(Order::Top));
    assert!(matches!(f.hear(Heard::Tick, t), Some(Order::Roll { .. })));
    assert!(f.position_at(t as f64).unwrap().abs() < 1.0, "the downbeat is not the top");
    for _ in 0..47 {
        t += period;
        f.hear(Heard::Tick, t);
    }
    // Two beats in: 47 ticks after the downbeat's.
    assert!((f.position_at(t as f64).unwrap() - 47.0 * 40.0).abs() < 1.0);
    assert_eq!(f.hear(Heard::Stop, t + 100), Some(Order::Halt { at: 48 * 40 }));
    assert_eq!(f.position_at(t as f64), None, "a stopped master has no moving place");
    // Ticks while stopped keep the tempo but not the place.
    for _ in 0..24 {
        t += period;
        assert_eq!(f.hear(Heard::Tick, t), None);
    }
    assert_eq!(f.hear(Heard::Position(16), t), Some(Order::Locate { tick: 16 * 240 }));
    assert_eq!(f.hear(Heard::Continue, t + 10), None);
    t += period;
    assert!(matches!(f.hear(Heard::Tick, t), Some(Order::Roll { .. })));
    assert!((f.position_at(t as f64).unwrap() - 3840.0).abs() < 1.0);
    assert_eq!(f.hear(Heard::Position(32), t + 100), Some(Order::Relocate { tick: 32 * 240 }));
    t += period;
    f.hear(Heard::Tick, t);
    assert!((f.position_at(t as f64).unwrap() - 7680.0).abs() < 1.0, "the next tick is not at the new place");
    // A Start while running starts again from the top.
    assert_eq!(f.hear(Heard::Start, t + 100), Some(Order::Top));
    assert_eq!(f.motion(), Motion::Armed);
}

#[test]
fn only_the_clocks_messages_are_read() {
    assert_eq!(Heard::parse(&[0xF2, 0x10, 0x01]), Some(Heard::Position(144)));
    assert_eq!(Heard::parse(&[0xF2, 0x10]), None);
    assert_eq!(Heard::parse(&[0x90, 60, 100]), None);
    assert!(super::is_clock(0xF8) && super::is_clock(0xFC) && !super::is_clock(0xFE) && !super::is_clock(0xF0));
}
