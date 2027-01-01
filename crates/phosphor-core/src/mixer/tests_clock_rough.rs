//! Following rough masters through the whole mixer: a driver's poll grid,
//! clumps of ticks, wide jitter, a crystal that drifts, a stall, the
//! extremes of the tempo range; a clock with no Start joined; the downbeat
//! after a Start; Start and Stop hammered; going back to the song's own
//! clock; and what effects are told while the song is pulled into step.

use super::tests_clock_sim::{Jitter, Master, Sim, FRAMES, RATE};
use super::*;

/// What a run came to once the song had first come within a millisecond
/// of the master.
#[derive(Debug)]
struct Came {
    locked: f64,
    worst: f64,
    rms: f64,
    mean: f64,
    per_minute: f64,
}

/// Two seconds of clock, Start, then `minutes` of it; locked once within a
/// millisecond of where a delivery `late` on average leaves the song.
fn follow(mut master: Master, minutes: f64, late: f64) -> (Came, Sim) {
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(2.0, |_, _, _| {});
    sim.master.start();
    let started = sim.now;
    let (mut locked, mut changes_at) = (None, 0);
    let (mut worst, mut sum, mut sq, mut n) = (0.0f64, 0.0, 0.0, 0usize);
    sim.run(minutes * 60.0, |s, song, truth| {
        let Some(truth) = truth.filter(|_| s.transport.is_playing()) else { return };
        let ms = s.ms(song, truth);
        match locked {
            None if (ms + late).abs() < 1.0 => {
                locked = Some((s.now - started) / 1e6);
                changes_at = s.changes;
            }
            Some(_) => {
                worst = worst.max(ms.abs());
                sum += ms;
                sq += ms * ms;
                n += 1;
            }
            None => {}
        }
    });
    let n = n.max(1) as f64;
    let came = Came {
        locked: locked.unwrap_or(f64::INFINITY),
        worst,
        rms: (sq / n).sqrt(),
        mean: sum / n,
        per_minute: (sim.changes - changes_at) as f64 / minutes,
    };
    (came, sim)
}

/// Rough deliveries at everyday tempos: on the beat within a second and a
/// half, and after it within the delivery's own roughness — a poll grid
/// that makes every tick up to 4 ms late leaves the song that much late on
/// average, as no one can know better — changing tempo a few times a
/// minute at most.
#[test]
fn rough_deliveries_are_followed() {
    let cases = [
        ("±5 ms at 120", Master::new(120.0, 5_000.0), 3.0, 0.0),
        ("a 4 ms poll at 120", Master::with(120.0, Jitter::Poll(4_000.0)), 4.0, 2.0),
        ("a 4 ms poll and 1 ms at 174", Master::with(174.0, Jitter::PollPlus(4_000.0, 1_000.0)), 4.0, 2.5),
        ("clumps at 120", Master::with(120.0, Jitter::Clump), 1.5, 0.0),
        ("clumps at 90", Master::with(90.0, Jitter::Clump), 1.5, 0.0),
        ("400 BPM ±1 ms", Master::new(400.0, 1_000.0), 2.0, 0.0),
        ("20 BPM ±2 ms", Master::new(20.0, 2_000.0), 2.0, 0.0),
    ];
    for (name, master, worst, late) in cases {
        let (came, sim) = follow(master, 3.0, late);
        eprintln!("{name}: {came:?}, shows {:?}", sim.status.centibpm());
        assert!(came.locked < 1.5, "{name}: locked after {:.2} s", came.locked);
        // The spread about the average, the delivery's own lateness aside.
        let spread = (came.rms * came.rms - came.mean * came.mean).max(0.0).sqrt();
        assert!(came.worst < worst && spread < worst / 2.0, "{name}: {came:?}");
        assert!((came.mean + late).abs() < 1.0, "{name}: on average {:.2} ms off", came.mean);
        assert!(came.per_minute < 30.0, "{name}: {:.1} tempo changes a minute", came.per_minute);
    }
}

/// A crystal 0.05 % fast that wanders by as much again, with ±2 ms of
/// jitter — and the same on a poll grid with 0–5 ms more: followed.
#[test]
fn a_drifting_crystal_is_followed() {
    let mut steady = Master::new(120.06, 2_000.0);
    steady.wander = (0.0005, 30.0);
    let mut rough = Master::with(120.06, Jitter::PollPlus(4_000.0, 5_000.0));
    rough.wander = (0.0005, 20.0);
    // The wander is a real tempo change, followed: a few more steps.
    for (name, master, worst, late) in [("drifting ±2 ms", steady, 1.5, 0.0), ("drifting, polled and late", rough, 5.0, 4.5)] {
        let (came, _) = follow(master, 3.0, late);
        eprintln!("{name}: {came:?}");
        assert!(came.locked < 1.5 && came.worst < worst + late && came.per_minute < 40.0, "{name}: {came:?}");
    }
}

/// The master's MIDI thread stalls once: one, two, three or five ticks
/// held and sent together. Twenty seconds on, the song is on the beat.
#[test]
fn a_stall_leaves_the_song_on_the_beat() {
    for held in [1u32, 2, 3, 5] {
        let mut sim = Sim::new(Master::new(120.0, 500.0));
        sim.run(1.0, |_, _, _| {});
        sim.master.start();
        sim.run(10.0, |_, _, _| {});
        sim.master.jitter = Jitter::Clump;
        sim.master.clump_left = held + 1;
        sim.master.once = true;
        sim.run(0.2, |_, _, _| {});
        let mut tail = Vec::new();
        sim.run(20.0, |s, song, truth| tail.push(s.ms(song, truth.unwrap())));
        let last = tail[tail.len() - 200..].iter().sum::<f64>() / 200.0;
        eprintln!("a stall of {held}: 20 s later {last:+.2} ms");
        assert!(last.abs() < 1.0, "a stall of {held} ticks left the song {last:+.2} ms off");
        assert!(sim.status.centibpm().is_some_and(|c| c.abs_diff(12_000) <= 5));
    }
}

/// A clock and nothing else, running a minute, and play pressed with the
/// playhead at the top: the song comes in at the top, on the master's
/// next bar line — not at the master's running count.
#[test]
fn play_against_a_bare_clock_comes_in_at_the_playhead() {
    let mut master = Master::new(120.0, 1_000.0);
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(60.0, |_, _, _| {});
    assert_eq!(sim.status.state(), FollowState::Free);
    sim.transport.play();
    let mut first = None;
    sim.run(3.0, |s, song, _| {
        if s.transport.is_playing() && first.is_none() {
            first = Some(song);
        }
    });
    let first = first.expect("never came in");
    // In the block before the bar line: a block is eleven ticks.
    assert!(first < 12.0, "came in at tick {first}, bar {:.1}", first / 3840.0 + 1.0);
}

/// Start with the clock running before it, as most hardware does: the
/// first downbeat plays within a block of the master's, not a block and a
/// half and the output's latency after it.
#[test]
fn the_downbeat_after_a_start_is_on_time() {
    let mut master = Master::new(120.0, 0.0);
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(2.0, |_, _, _| {});
    // The Start a whole tick ahead of its downbeat, as many send it.
    let at = sim.master.due - sim.master.period() * 0.9;
    sim.master.send(at, &[0xFA]);
    sim.master.running = true;
    sim.master.last = (0.0, 0.0);
    let mut first = None;
    let mut worst = 0.0f64;
    sim.run(1.0, |s, song, truth| {
        // From the first block heard after the downbeat: the one it falls
        // in starts before it.
        if let Some(t) = truth.filter(|_| s.transport.is_playing() && s.master.last.0 > 0.0) {
            let ms = s.ms(song, t);
            first.get_or_insert(ms);
            worst = worst.max(ms.abs());
        }
    });
    let first = first.expect("never rolled");
    eprintln!("the downbeat: first block {first:.2} ms, worst {worst:.2} ms");
    assert!(first.abs() < 0.5 && worst < 1.0, "first block {first:.2} ms, worst {worst:.2} ms");
}

/// Start and Stop hammered, Continue before any Start, the furthest song
/// position there is, a Start with no clock at all: nothing breaks.
#[test]
fn a_hammered_transport_stays_sane() {
    let mut sim = Sim::new(Master::new(120.0, 1_000.0));
    sim.run(1.0, |_, _, _| {});
    let at = sim.master.due - 500.0;
    sim.master.send(at, &[0xFB]);
    sim.run(0.5, |_, _, _| {});
    for i in 0..200 {
        let at = sim.master.due - 100.0 - f64::from(i % 3);
        sim.master.send(at, if i % 2 == 0 { &[0xFA] } else { &[0xFC] });
        sim.run(0.003, |_, _, _| {});
    }
    let at = sim.master.due - 500.0;
    sim.master.send(at, &[0xF2, 0x7F, 0x7F]);
    sim.run(0.2, |_, _, _| {});
    assert!(!sim.transport.is_playing(), "the hammering left the song playing after a Stop");
    assert_eq!(sim.transport.position_ticks(), 0x3FFF * 240, "the furthest song position was not taken");
    let mut alone = Master::new(120.0, 0.0);
    alone.due = 1e18;
    let mut sim = Sim::new(alone);
    sim.master.send(500_000.0, &[0xFA]);
    sim.run(2.0, |_, _, _| {});
    assert!(!sim.transport.is_playing(), "a Start with no clock rolled");
    assert_eq!(sim.status.state(), FollowState::Waiting);
}

/// Back to the song's own clock while playing: the playhead carries on and
/// the song's own tempo is back at once.
#[test]
fn back_to_the_songs_own_clock_mid_play() {
    let mut sim = Sim::new(Master::new(123.3, 1_000.0));
    sim.run(1.0, |_, _, _| {});
    sim.master.start();
    sim.run(5.0, |_, _, _| {});
    let before = sim.transport.position_exact(RATE);
    sim.tx.send(MixerCommand::FollowClock(false)).unwrap();
    let mut seen = Vec::new();
    sim.run(0.1, |s, song, _| seen.push((song, s.transport.tempo_centi())));
    let block_ticks = FRAMES as f64 * 123.3 * 960.0 / 60.0 / f64::from(RATE);
    assert!((seen[0].0 - before).abs() < block_ticks * 1.5, "the playhead jumped from {before} to {}", seen[0].0);
    assert!(seen[1..].iter().all(|&(_, t)| t == 12_000), "the song's tempo did not come back: {:?}", &seen[..3]);
}

/// Pulled into step by a correction, the playhead runs a hair fast or
/// slow; what the block's effects are told is the master's tempo all the
/// same — a synced delay must not bend with the steering.
#[test]
fn effects_hear_the_masters_tempo_not_the_steering() {
    let mut master = Master::new(123.0, 1_000.0);
    master.running = false;
    let mut sim = Sim::new(master);
    sim.run(2.0, |_, _, _| {});
    sim.master.start();
    let (mut steered, mut told) = (0, Vec::new());
    sim.run(3.0, |s, _, _| {
        if s.transport.is_playing() {
            let transport = s.transport.tempo_centi();
            let base = s.status.centibpm().unwrap();
            if transport != base {
                steered += 1;
            }
            told.push(base);
        }
    });
    assert!(steered > 0, "the song was never steered: nothing to hear");
    let mut fx = Vec::new();
    for _ in 0..3 {
        let tick = sim.transport.position_ticks();
        let (bpm, _) = sim.mixer.block_tempo(&sim.transport, tick, FRAMES);
        fx.push((bpm * 100.0).round() as u32);
        sim.run(0.5, |_, _, _| {});
    }
    assert!(fx.iter().all(|&b| b.abs_diff(12_300) <= 3), "effects heard {fx:?}, the master is 123.00");
}
