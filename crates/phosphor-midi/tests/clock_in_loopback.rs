//! A clock sent into a real system MIDI port and followed back out of it:
//! a virtual source this test makes, sending 120 BPM from a thread of its
//! own, read by an ordinary input connection stamped as Phosphor's input
//! callbacks stamp — so the operating system's own MIDI jitter is in it.
//!
//! Where the system cannot make a virtual port the test says so and
//! passes; the follower's own tests cover the rules with made-up time.

#![cfg(unix)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use midir::os::unix::VirtualOutput;
use phosphor_midi::clock::now_micros;
use phosphor_midi::clock_in::follow::Follower;
use phosphor_midi::clock_in::Heard;

/// What came in, and when, as the input callback stamps it.
type Arrivals = Arc<Mutex<Vec<(u64, Vec<u8>)>>>;

/// A wall-clock run through a virtual port, so it is run on purpose
/// (`cargo test -p phosphor-midi --test clock_in_loopback -- --ignored`)
/// on a quiet machine, as the clock-out loopback is.
#[test]
#[ignore = "wall-clock timing through a virtual port; run on a quiet machine"]
fn a_clock_through_a_virtual_port_is_followed() {
    phosphor_midi::clock::init();
    let name = format!("phosphor-clock-in-{}", std::process::id());
    let Ok(output) = midir::MidiOutput::new("phosphor-clock-in-test") else {
        eprintln!("no MIDI on this system: nothing to measure");
        return;
    };
    let Ok(mut source) = output.create_virtual(&name) else {
        eprintln!("this system makes no virtual ports: nothing to measure");
        return;
    };
    let Ok(input) = midir::MidiInput::new("phosphor-clock-in-reader") else { return };
    let end = Instant::now() + Duration::from_secs(5);
    let port = loop {
        if let Some(port) = input.ports().into_iter().find(|p| input.port_name(p).is_ok_and(|n| n.contains(&name))) {
            break port;
        }
        if Instant::now() > end {
            eprintln!("the virtual port never showed in the port list: nothing to measure");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let heard: Arrivals = Arc::default();
    let sink = heard.clone();
    let _connection = input
        .connect(&port, "phosphor-in", move |_, bytes, _| sink.lock().unwrap().push((now_micros(), bytes.to_vec())), ())
        .expect("the virtual port would not open");
    std::thread::sleep(Duration::from_millis(100));

    // Start, then ten seconds of 120 BPM, each tick sent when it is due.
    let tick = Duration::from_micros(20_833);
    let started = Instant::now() + Duration::from_millis(50);
    let first = now_micros() + 50_000;
    source.send(&[0xFA]).unwrap();
    for i in 0..240u32 {
        let due = started + tick * i;
        while Instant::now() < due {
            std::thread::sleep(Duration::from_micros(200));
        }
        source.send(&[0xF8]).unwrap();
    }
    std::thread::sleep(Duration::from_millis(100));

    let got = heard.lock().unwrap().clone();
    let mut follower = Follower::default();
    let mut worst: f64 = 0.0;
    let mut ticks = 0;
    for (at, bytes) in &got {
        let Some(message) = Heard::parse(bytes) else { continue };
        follower.hear(message, *at);
        if message == Heard::Tick {
            ticks += 1;
            // Past the first two beats, the place as the tick arrives
            // against where the sender meant it.
            if ticks > 48 {
                let meant = f64::from(ticks - 1) * 40.0;
                let place = follower.position_at(first as f64 + f64::from(ticks - 1) * 20_833.0).unwrap();
                worst = worst.max((place - meant).abs() / 40.0 * 20.833);
            }
        }
    }
    let tempo = follower.clock.centibpm().unwrap_or(0);
    eprintln!("through a virtual port: {ticks} ticks, tempo {:.2} bpm, place at worst {worst:.2} ms from the sender's", f64::from(tempo) / 100.0);
    assert_eq!(ticks, 240, "ticks were lost");
    assert!(tempo.abs_diff(12_000) <= 10, "tempo {tempo}");
    // The sender's own sleeps and the system's delivery, together.
    assert!(worst < 3.0, "the place was {worst:.2} ms out");
}
