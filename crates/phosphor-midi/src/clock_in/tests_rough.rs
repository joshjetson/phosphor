//! Rough masters: ticks late, lost, held back and sent in clumps, fast
//! clocks with wide jitter, a crystal that drifts. Each reading is fed as
//! the input callback would stamp it; the follower's count, tempo and
//! place are held against the truth.

use super::follow::Follower;
use super::Heard;

/// A cheap repeatable noise in -1..1.
fn noise(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((*seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
}

/// What a run came to after its first hundred ticks: the worst tempo
/// error in BPM, the worst place error in milliseconds, and how many ticks
/// the count ended off by.
#[derive(Debug)]
struct Came {
    tempo: f64,
    place_ms: f64,
    count_off: i64,
}

/// `ticks` ticks due at `due(i)`, each arriving at `arrive(i, due)` (kept
/// in order, as one cable keeps them), the tempo held against `bpm`.
fn run(bpm: f64, ticks: usize, due: impl Fn(usize) -> f64, mut arrive: impl FnMut(usize, f64) -> Option<f64>) -> Came {
    let mut f = Follower::default();
    f.hear(Heard::Start, 900_000);
    let (mut tempo, mut place_ms, mut last) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..ticks {
        let truth = due(i);
        let Some(t) = arrive(i, truth) else { continue };
        let t = t.max(last);
        last = t;
        f.hear(Heard::Tick, t as u64);
        if i > 100 {
            let period = due(i + 1) - truth;
            tempo = tempo.max((f64::from(f.clock.centibpm().unwrap()) / 100.0 - bpm).abs());
            let at = f.position_at(truth).unwrap();
            place_ms = place_ms.max(((at - i as f64 * 40.0) / 40.0 * period / 1000.0).abs());
        }
    }
    let count_off = f.place() / 40 - (ticks as i64 - 1);
    Came { tempo, place_ms, count_off }
}

fn steady(bpm: f64) -> impl Fn(usize) -> f64 {
    let p = 60e6 / (bpm * 24.0);
    move |i| 1_000_000.0 + i as f64 * p
}

fn jittered(amount: f64, seed: u64) -> impl FnMut(usize, f64) -> Option<f64> {
    let mut seed = seed;
    move |_, t| Some(t + noise(&mut seed) * amount)
}

/// One tick 11 ms late at 120 (more than half a tick), one 8 ms late at
/// 174: counted once, the tempo unmoved, the place on time.
#[test]
fn a_late_tick_is_one_tick_late() {
    for (bpm, late) in [(120.0, 11_000.0), (174.0, 8_000.0)] {
        let mut jitter = jittered(2_000.0, 7);
        let came = run(bpm, 3000, steady(bpm), |i, t| jitter(i, t).map(|a| if i == 600 { t + late } else { a }));
        eprintln!("{bpm} bpm, one tick {late} us late: {came:?}");
        assert_eq!(came.count_off, 0, "{bpm}: the count is off");
        assert!(came.tempo < 0.15 && came.place_ms < 1.0, "{bpm}: {came:?}");
    }
}

/// One tick lost on the way: counted all the same, and the tempo does not
/// swing for it.
#[test]
fn a_lost_tick_is_counted_and_the_tempo_holds() {
    let mut jitter = jittered(2_000.0, 7);
    let came = run(120.0, 3000, steady(120.0), |i, t| if i == 600 { None } else { jitter(i, t) });
    eprintln!("one tick lost: {came:?}");
    assert_eq!(came.count_off, 0);
    assert!(came.tempo < 0.15 && came.place_ms < 1.0, "{came:?}");
}

/// The master's MIDI thread stalls: one, two or three ticks held and sent
/// with the one after, with one stamp. Nothing is counted twice.
#[test]
fn held_ticks_are_counted_once() {
    for held in 1..=3usize {
        let due = steady(120.0);
        let came = run(120.0, 2000, &due, |i, t| Some(if (600..600 + held).contains(&i) { due(600 + held) } else { t }));
        eprintln!("{held} held: {came:?}");
        assert_eq!(came.count_off, 0, "{held} held");
        assert!(came.tempo < 0.05 && came.place_ms < 0.5, "{held} held: {came:?}");
    }
}

/// Clumps: every three or four ticks delivered together with the last
/// one's stamp, all the time — what a driver that polls does. The tempo
/// and place hold.
#[test]
fn clumps_of_ticks_hold_tempo_and_place() {
    for bpm in [90.0, 120.0, 174.0] {
        let due = steady(bpm);
        let mut seed = 3;
        let mut release = 0usize;
        // Ticks i..=release go together, when the last of them is due.
        let came = run(bpm, 4000, &due, |i, _| {
            if i == 0 || i > release {
                release = (i + 2 + ((noise(&mut seed) + 1.0) * 0.99) as usize).min(3999);
            }
            Some(due(release))
        });
        eprintln!("{bpm} bpm in clumps: {came:?}");
        assert_eq!(came.count_off, 0, "{bpm}");
        assert!(came.tempo < 0.2 && came.place_ms < 2.0, "{bpm}: {came:?}");
    }
}

/// Wide jitter at everyday tempos — 174 BPM at ±3 ms, 140 at ±5 ms — is
/// counted right and followed within the jitter's own reach.
#[test]
fn wide_jitter_at_everyday_tempos_holds() {
    for (bpm, jitter) in [(174.0, 3_000.0), (140.0, 5_000.0)] {
        let came = run(bpm, 4000, steady(bpm), jittered(jitter, 13));
        eprintln!("{bpm} bpm ±{jitter} us: {came:?}");
        assert_eq!(came.count_off, 0, "{bpm}");
        assert!(came.tempo < 0.3 && came.place_ms < jitter / 1000.0 * 0.5, "{bpm}: {came:?}");
    }
}

/// Fast clocks with wide jitter: 300 BPM at ±2.5 ms, 400 at ±2.5 ms —
/// jitter of a third of a tick and more. Counted right; the tempo within
/// a per cent and the place within the jitter itself, where before a
/// jittery 300 BPM clock ran 25 ms out for good.
#[test]
fn fast_clocks_with_wide_jitter_hold() {
    for bpm in [300.0, 400.0] {
        let came = run(bpm, 6000, steady(bpm), jittered(2_500.0, 11));
        eprintln!("{bpm} bpm ±2.5 ms: {came:?}");
        assert_eq!(came.count_off, 0, "{bpm}");
        assert!(came.tempo < bpm * 0.01 && came.place_ms < 2.5 * 1.2, "{bpm}: {came:?}");
    }
}

/// A master whose crystal runs 0.05 % fast and wanders by as much again
/// every half minute, with ±2 ms of jitter: followed within a millisecond
/// and a half for five minutes.
#[test]
fn a_drifting_crystal_is_followed() {
    let base = 60e6 / (120.06 * 24.0);
    // The wander integrated: time of tick i.
    let due = move |i: usize| {
        let mut t = 1_000_000.0;
        let step = 200;
        let whole = i / step;
        for k in 0..whole {
            t += step as f64 * base / (1.0 + 0.0005 * (k as f64 * step as f64 * base / 1e6 / 30.0 * std::f64::consts::TAU).sin());
        }
        t + (i % step) as f64 * base / (1.0 + 0.0005 * (whole as f64 * step as f64 * base / 1e6 / 30.0 * std::f64::consts::TAU).sin())
    };
    let came = run(120.06, 14_000, due, jittered(2_000.0, 5));
    eprintln!("drifting crystal: {came:?}");
    assert_eq!(came.count_off, 0);
    // The tempo moves with the wander; the place must not.
    assert!(came.place_ms < 1.5, "{came:?}");
}

/// A tick late by anything up to three quarters of one, and the next one
/// lost: both counted, at every tempo — where the late reading used to
/// hide the gap and leave the song a tick behind for good.
#[test]
fn a_late_tick_then_a_lost_one_is_counted_right() {
    for bpm in [90.0, 120.0, 174.0] {
        for late in [2_000.0, 5_000.0, 8_000.0, 11_000.0, 15_000.0] {
            let late = late * 120.0 / bpm;
            let mut jitter = jittered(1_000.0, 11);
            let came = run(bpm, 3000, steady(bpm), |i, t| match i {
                601 => None,
                600 => Some(t + late),
                _ => jitter(i, t),
            });
            assert_eq!(came.count_off, 0, "{bpm} bpm, a tick {late:.0} us late then one lost: {came:?}");
        }
    }
}

/// Clumps of ticks — pairs, ones and twos, threes and fours — with a
/// Start landing among them, at every tempo and every place: the ticks
/// after the Start are counted exactly, however the bursts before it were.
#[test]
fn a_start_among_clumps_counts_from_the_start() {
    let mut cases = Vec::new();
    for bpm in [90.0, 120.0, 174.0, 240.0] {
        for start in [0usize, 1, 10, 30, 48] {
            cases.extend([(bpm, start, 2, 0.0), (bpm, start, 1, 2.0), (bpm, start, 3, 2.0)]);
        }
    }
    for bpm in [60.0, 75.0, 90.0, 100.0, 110.0, 120.0, 140.0, 174.0] {
        for start in [48usize, 97, 150] {
            cases.push((bpm, start, 3, 2.0));
        }
    }
    for (bpm, start, base, spread) in cases {
        let off = clumped_start(bpm, start, base, spread);
        assert_eq!(off, 0, "{bpm} bpm, clumps of {base}+{spread}, Start after {start} ticks: {off} ticks off");
    }
}

/// Clumps of `base` ticks and up to `spread` more, each sent when its last
/// is due, a Start after `start` ticks (what is held before it let go with
/// it, as one queue does): how many ticks off the count ends.
fn clumped_start(bpm: f64, start: usize, base: u32, spread: f64) -> i64 {
    let p = 60e6 / (bpm * 24.0);
    let (mut f, mut seed, mut held, mut left) = (Follower::default(), 3u64, Vec::new(), 0u32);
    let mut events: Vec<(f64, bool)> = Vec::new();
    for i in 0..2000usize {
        let t = 1_000_000.0 + i as f64 * p;
        if i == start {
            let at = t - 1000.0;
            events.extend(held.drain(..).map(|_: usize| (at, true)));
            left = 0;
            events.push((at, false));
        }
        if left == 0 {
            left = base + ((noise(&mut seed) + 1.0) / 2.0 * spread) as u32;
        }
        held.push(i);
        left -= 1;
        if left == 0 {
            events.extend(held.drain(..).map(|_| (t, true)));
        }
    }
    let sent_after = events.iter().skip_while(|e| e.1).filter(|e| e.1).count() as i64;
    for (at, tick) in events {
        f.hear(if tick { Heard::Tick } else { Heard::Start }, at as u64);
    }
    f.place() / 40 - (sent_after - 1)
}
