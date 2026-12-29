//! Out of a real system MIDI port and back in: a virtual input this test
//! makes, opened by name as any synth's port is, read back with the time
//! each message arrived.
//!
//! Where the system cannot make a virtual port (Windows, a Linux box with
//! no ALSA sequencer, a CI machine without CoreMIDI) the test says so and
//! passes: there is nothing to measure there, and the scheduler's own
//! tests cover the rules.

#![cfg(unix)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use midir::os::unix::VirtualInput;
use phosphor_midi::clock::now_micros;
use phosphor_midi::out::ports::OutPorts;
use phosphor_midi::out::schedule::{ClockMode, ClockOut};
use phosphor_midi::out::{OutEvent, CLOCK};

type Heard = Arc<Mutex<Vec<(u64, Vec<u8>)>>>;

fn wait(until: impl Fn() -> bool, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if until() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    until()
}

/// A wall-clock measurement through a real virtual port, so it is run on
/// purpose (`cargo test -p phosphor-midi --test loopback -- --ignored`) on
/// a quiet machine, like the other timing tests: a machine busy with other
/// builds, or a shared CI runner, can hold the sender back past any bound.
/// The scheduler's own timing is proven exactly by the unit tests.
#[test]
#[ignore = "wall-clock timing through a virtual port; run on a quiet machine"]
fn notes_and_clock_arrive_back_on_time() {
    phosphor_midi::clock::init();
    let name = format!("phosphor-loopback-{}", std::process::id());
    let heard: Heard = Arc::default();
    let Ok(input) = midir::MidiInput::new("phosphor-loopback-test") else {
        eprintln!("no MIDI on this system: nothing to measure");
        return;
    };
    let sink = heard.clone();
    let Ok(_virtual) = input.create_virtual(&name, move |_, bytes, _| sink.lock().unwrap().push((now_micros(), bytes.to_vec())), ()) else {
        eprintln!("this system makes no virtual ports: nothing to measure");
        return;
    };
    let (mut ports, mut tx) = OutPorts::start();
    // As the engine says while the song plays.
    tx.set_busy(true);
    ports.want([name.as_str()]);
    let end = Instant::now() + Duration::from_secs(5);
    while !ports.is_open(&name) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
        ports.rescan();
    }
    if !ports.is_open(&name) {
        eprintln!("the virtual port never showed in the port list: nothing to measure");
        return;
    }
    ports.set_clock(&name, ClockOut { mode: ClockMode::Play, offset_us: 0 });
    let slot = ports.slot(&name).unwrap();
    std::thread::sleep(Duration::from_millis(50));

    // Two beats of clock at 120 and a bassline under it.
    let start = now_micros() + 50_000;
    let tick = 20_833u64;
    tx.push(OutEvent::bytes(start, CLOCK, &[0xFA]));
    for i in 0..48u64 {
        tx.push(OutEvent::bytes(start + i * tick, CLOCK, &[0xF8]));
    }
    for (i, key) in [36u8, 43, 48, 43].iter().enumerate() {
        let at = start + i as u64 * 250_000;
        tx.push(OutEvent::bytes(at, slot, &[0x92, *key, 100]));
        tx.push(OutEvent::bytes(at + 200_000, slot, &[0x82, *key, 0]));
    }
    assert!(wait(|| heard.lock().unwrap().len() >= 57, 5), "only {} came back", heard.lock().unwrap().len());

    let got = heard.lock().unwrap().clone();
    let ticks: Vec<u64> = got.iter().filter(|(_, b)| b == &vec![0xF8]).map(|(t, _)| *t).collect();
    assert_eq!(ticks.len(), 48);
    let lateness: Vec<i64> = ticks.iter().enumerate().map(|(i, t)| *t as i64 - (start + i as u64 * tick) as i64).collect();
    let gaps: Vec<i64> = ticks.windows(2).map(|w| w[1] as i64 - w[0] as i64 - tick as i64).collect();
    let worst_late = lateness.iter().copied().max().unwrap();
    let earliest = lateness.iter().copied().min().unwrap();
    let worst_gap = gaps.iter().map(|g| g.abs()).max().unwrap();
    let mean_gap = gaps.iter().map(|g| g.abs()).sum::<i64>() as f64 / gaps.len() as f64;
    let sent_late = ports.stats().latest_us.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!(
        "clock through the port: {} ticks, late {earliest}..{worst_late} us, spacing error mean {mean_gap:.0} us, worst {worst_gap} us; the sender's latest {sent_late} us",
        ticks.len()
    );
    assert!(earliest >= -500, "a tick arrived {earliest} us before it was due");
    // Typically tens of microseconds; the bound is loose because a test
    // machine busy with other builds can hold any thread back that long.
    assert!(worst_late < 5_000, "a tick arrived {worst_late} us late");
    assert!(worst_gap < 5_000, "tick spacing off by {worst_gap} us");

    let notes: Vec<_> = got.iter().filter(|(_, b)| b[0] & 0xF0 == 0x90).collect();
    assert_eq!(notes.iter().map(|(_, b)| b[1]).collect::<Vec<_>>(), vec![36, 43, 48, 43]);
    for (i, (t, _)) in notes.iter().enumerate() {
        let late = *t as i64 - (start + i as u64 * 250_000) as i64;
        assert!((-500..5_000).contains(&late), "note {i} {late} us off");
    }
    assert_eq!(got.iter().filter(|(_, b)| b[0] == 0x82).count(), 4, "a note was left hanging");
    assert!(got.iter().all(|(_, b)| b[0] == 0xF8 || b[0] == 0xFA || b[0] & 0x0F == 2), "a message on the wrong channel");
}
