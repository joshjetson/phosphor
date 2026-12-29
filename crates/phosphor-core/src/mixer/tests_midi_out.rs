//! MIDI to hardware from the mixer: what a routed track and the clock push
//! onto the sender's ring, and when they are stamped for. The blocks are
//! run at a steady, made-up pace (`process_at`), so the stamps can be held
//! to the frame.

use super::tests::{apply_all, setup_mixer};
use super::*;
use crate::clip::ClipEvent;
use crate::tempo_map::{TempoMap, TempoPoint};
use phosphor_midi::out::{ring, OutEvent, OutKind, OutRx, CLOCK};

const RATE: u32 = 44_100;
const FRAMES: usize = 256;

/// One block's length, in microseconds.
fn block_us() -> f64 {
    FRAMES as f64 * 1e6 / f64::from(RATE)
}

/// A mixer with the ring, and an external track 0 on port 3, channel 6,
/// playing a clip of quarter notes on C4 and D4.
fn rig(latency_us: i32) -> (Mixer, Sender<MixerCommand>, Arc<Transport>, OutRx, Arc<TrackHandle>) {
    let (mut mixer, tx, _takes, transport) = setup_mixer();
    let (out, rx) = ring();
    tx.send(MixerCommand::SetMidiOut(out)).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: handle.clone() }).unwrap();
    tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 3, channel: 5, latency_us }) }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: Transport::PPQ * 4 }).unwrap();
    let q = Transport::PPQ;
    tx.send(MixerCommand::UpdateClip {
        track_id: 0,
        clip_index: 0,
        events: vec![
            ClipEvent::new(0, 0x90, 60, 100),
            ClipEvent::new(q / 2, 0x80, 60, 0),
            ClipEvent::new(q, 0xB0, 1, 64),
            ClipEvent::new(q, 0x90, 62, 90),
            ClipEvent::new(q + q / 2, 0x80, 62, 0),
            ClipEvent::new(2 * q, 0x90, 64, 80),
            ClipEvent::new(4 * q - 10, 0x80, 64, 0),
        ],
    })
    .unwrap();
    apply_all(&mut mixer);
    (mixer, tx, transport, rx, handle)
}

/// Run `blocks` blocks at the steady pace, starting at block `from`, and
/// gather what was pushed.
fn run(mixer: &mut Mixer, transport: &Transport, rx: &mut OutRx, from: usize, blocks: usize) -> Vec<OutEvent> {
    let mut output = vec![0.0f32; FRAMES * 2];
    let mut got = Vec::new();
    for i in from..from + blocks {
        let now = 1_000_000 + (i as f64 * block_us()) as u64;
        mixer.process_at(&mut output, &[], transport, now);
        transport.advance_on(FRAMES as u32, RATE, mixer.tempo_map());
        while let Some(e) = rx.pop() {
            got.push(e);
        }
    }
    got
}

fn bytes(e: &OutEvent) -> Option<Vec<u8>> {
    match e.kind {
        OutKind::Bytes { len, bytes } => Some(bytes[..usize::from(len)].to_vec()),
        _ => None,
    }
}

#[test]
fn a_routed_track_sends_its_clip_on_its_channel_on_the_beat() {
    let (mut mixer, _tx, transport, mut rx, _h) = rig(0);
    transport.play();
    let got = run(&mut mixer, &transport, &mut rx, 0, 200);
    let notes: Vec<_> = got.iter().filter(|e| e.dest == 3).filter_map(|e| bytes(e).map(|b| (e.at, b))).collect();
    let (first, _) = notes[0];
    assert_eq!(notes[0].1, vec![0x95, 60, 100]);
    // Heard a block after it is rendered: nothing reported a device's
    // latency, so a block it is.
    assert_eq!(first, 1_000_000 + block_us() as u64);
    // The second beat is half a second on, as the built-in synths play
    // it: a clip note is placed to the tick, half a millisecond at 120.
    let d4 = notes.iter().find(|(_, b)| b == &vec![0x95, 62, 90]).expect("the second note went out");
    let error = d4.0 as f64 - first as f64 - 500_000.0;
    let tick_us = 60e6 / (120.0 * Transport::PPQ as f64);
    assert!(error.abs() <= tick_us, "beat two off by {error:.1} us");
    // Its controller lane goes with it, rechannelled.
    assert!(notes.iter().any(|(at, b)| b == &vec![0xB5, 1, 64] && *at == d4.0));
    assert!(notes.iter().all(|(_, b)| b[0] & 0x0F == 5), "a message left on the wrong channel");
}

#[test]
fn a_synth_that_sounds_late_is_sent_early() {
    let (mut mixer, _tx, transport, mut rx, _h) = rig(3_000);
    transport.play();
    let got = run(&mut mixer, &transport, &mut rx, 0, 2);
    let first = got.iter().find(|e| bytes(e).is_some()).unwrap();
    assert_eq!(first.at, 1_000_000 + block_us() as u64 - 3_000);
}

#[test]
fn stopping_mid_note_ends_it() {
    let (mut mixer, _tx, transport, mut rx, _h) = rig(0);
    transport.play();
    // Into the third beat: E4 is sounding.
    let mut got = run(&mut mixer, &transport, &mut rx, 0, 230);
    assert!(got.iter().any(|e| bytes(e) == Some(vec![0x95, 64, 80])));
    transport.stop();
    got = run(&mut mixer, &transport, &mut rx, 230, 3);
    assert!(got.iter().any(|e| bytes(e) == Some(vec![0x85, 64, 0])), "the sounding note got no off: {got:?}");
    assert!(got.iter().any(|e| e.kind == OutKind::Release { channel: 5 } && e.dest == 3), "no release on the stop");
}

#[test]
fn a_muted_track_sends_nothing_and_lets_go_once() {
    let (mut mixer, _tx, transport, mut rx, handle) = rig(0);
    transport.play();
    run(&mut mixer, &transport, &mut rx, 0, 10);
    handle.config.muted.store(true, std::sync::atomic::Ordering::Relaxed);
    let got = run(&mut mixer, &transport, &mut rx, 10, 200);
    let releases = got.iter().filter(|e| matches!(e.kind, OutKind::Release { .. })).count();
    assert_eq!(releases, 1);
    assert!(got.iter().all(|e| bytes(e).is_none() || e.dest == CLOCK), "a muted track sent notes");
}

#[test]
fn moving_the_route_cuts_the_old_one() {
    let (mut mixer, tx, transport, mut rx, _h) = rig(0);
    transport.play();
    run(&mut mixer, &transport, &mut rx, 0, 10);
    tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 3, channel: 9, latency_us: 0 }) }).unwrap();
    let got = run(&mut mixer, &transport, &mut rx, 10, 1);
    assert_eq!(got.first().map(|e| (e.dest, e.kind)), Some((3, OutKind::Cut { channel: 5 })));
    // A turn of the latency alone cuts nothing.
    tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 3, channel: 9, latency_us: 500 }) }).unwrap();
    let got = run(&mut mixer, &transport, &mut rx, 11, 1);
    assert!(got.iter().all(|e| !matches!(e.kind, OutKind::Cut { .. })));
    tx.send(MixerCommand::RemoveTrack { track_id: 0 }).unwrap();
    let got = run(&mut mixer, &transport, &mut rx, 12, 1);
    assert_eq!(got.first().map(|e| e.kind), Some(OutKind::Cut { channel: 9 }));
}

/// The fader and the pan reach the synth as CC 7 and CC 10 on its
/// channel — but only once they move: a song opened and played leaves the
/// synth's own volume and pan alone.
#[test]
fn the_fader_and_pan_go_out_as_cc7_and_cc10_once_they_move() {
    let (mut mixer, tx, transport, mut rx, handle) = rig(0);
    let mix = |got: &[OutEvent]| -> Vec<Vec<u8>> {
        got.iter().filter_map(bytes).filter(|b| b[0] == 0xB5 && (b[1] == 7 || b[1] == 10)).collect()
    };
    transport.play();
    let got = run(&mut mixer, &transport, &mut rx, 0, 20);
    assert!(mix(&got).is_empty(), "playing changed the synth's volume: {:?}", mix(&got));
    handle.config.set_volume(0.25);
    tx.send(MixerCommand::SetPan { track_id: 0, pan: -1.0 }).unwrap();
    let got = run(&mut mixer, &transport, &mut rx, 20, 3);
    assert_eq!(mix(&got), vec![vec![0xB5, 7, 64], vec![0xB5, 10, 0]], "−12 dB is CC 7 64 and hard left CC 10 0");
    // Still: nothing more.
    let got = run(&mut mixer, &transport, &mut rx, 23, 20);
    assert!(mix(&got).is_empty());
    assert_eq!((volume_cc(1.0), volume_cc(2.0), volume_cc(0.0), pan_cc(0.0), pan_cc(1.0)), (127, 127, 0, 64, 127));
}

/// A fader ridden every block of a tiny buffer sends CC 7 no more than
/// once a millisecond — a five-pin cable's pace — and the value it ends
/// on still goes out.
#[test]
fn a_fast_ride_is_sent_at_the_cable_s_pace_and_ends_where_it_stopped() {
    let (mut mixer, _tx, transport, mut rx, handle) = rig(0);
    transport.play();
    const SMALL: usize = 16;
    let small_us = SMALL as f64 * 1e6 / f64::from(RATE);
    let mut output = vec![0.0f32; SMALL * 2];
    let mut sent = Vec::new();
    let blocks = 120;
    for i in 0..blocks + 40 {
        if i < blocks {
            handle.config.set_volume(0.1 + 0.9 * (i as f32 / blocks as f32));
        }
        let now = 1_000_000 + (i as f64 * small_us) as u64;
        mixer.process_at(&mut output, &[], &transport, now);
        transport.advance_on(SMALL as u32, RATE, mixer.tempo_map());
        while let Some(e) = rx.pop() {
            if let Some(b) = bytes(&e).filter(|b| b[0] == 0xB5 && b[1] == 7) {
                sent.push((e.at, b[2]));
            }
        }
    }
    let span_ms = blocks as f64 * small_us / 1000.0;
    assert!(sent.len() as f64 <= span_ms + 2.0, "{} sends in {span_ms:.1} ms", sent.len());
    assert!(sent.windows(2).all(|w| w[1].0 - w[0].0 >= super::midi_out::MIX_GAP_US), "two sends inside a millisecond");
    assert_eq!(sent.last().map(|s| s.1), Some(volume_cc(0.1 + 0.9 * ((blocks - 1) as f32 / blocks as f32))), "the last value never went out");
}

#[test]
fn a_mixer_without_the_ring_sends_nothing_and_sounds_the_same() {
    // The render's mixer is never given a ring: the same song renders the
    // same samples with a route or without one.
    let render = |route: bool| {
        let (mut mixer, tx, _takes, transport) = setup_mixer();
        super::tests::add_armed_synth(&tx, 0);
        if route {
            tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 0, channel: 0, latency_us: 0 }) })
                .unwrap();
        }
        transport.play();
        let mut output = vec![0.0f32; FRAMES * 2];
        let mut all = Vec::new();
        for i in 0..20 {
            let notes = if i == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
            mixer.process(&mut output, &notes, &transport);
            transport.advance(FRAMES as u32, RATE);
            all.extend_from_slice(&output);
        }
        all
    };
    assert_eq!(render(false), render(true));
}

/// A ring that filled lost events — maybe a note's off — so every routed
/// port lets go of everything at the next chance, once.
#[test]
fn a_full_ring_lets_every_routed_note_go_once_there_is_room() {
    let (mut mixer, tx, _takes, transport) = setup_mixer();
    let (mut out, mut rx) = ring();
    while out.dropped() == 0 {
        out.push(OutEvent::bytes(0, 0, &[0xF8]));
    }
    tx.send(MixerCommand::SetMidiOut(out)).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 3, channel: 5, latency_us: 0 }) }).unwrap();
    apply_all(&mut mixer);
    let release = |got: &[OutEvent]| got.iter().filter(|e| e.dest == 3 && e.kind == OutKind::Release { channel: phosphor_midi::out::ALL_CHANNELS }).count();
    // Still full: the release cannot fit, and is tried again once the
    // sender (here, the test) has drained the ring.
    let first = run(&mut mixer, &transport, &mut rx, 0, 1);
    assert_eq!(release(&first), 0);
    let got = run(&mut mixer, &transport, &mut rx, 1, 1);
    assert_eq!(release(&got), 1, "no release once the ring had room");
    let got = run(&mut mixer, &transport, &mut rx, 2, 10);
    assert_eq!(release(&got), 0, "the release went out again with nothing new dropped");
}

/// The sender may sleep only while nothing can come: stopped, no clock
/// running, nothing pushed for a second.
#[test]
fn the_engine_says_when_the_sender_may_sleep() {
    let (mut mixer, tx, _takes, transport) = setup_mixer();
    let (out, mut rx) = ring();
    let shared = out.shared();
    tx.send(MixerCommand::SetMidiOut(out)).unwrap();
    apply_all(&mut mixer);
    run(&mut mixer, &transport, &mut rx, 0, 1);
    assert!(!shared.busy(), "busy with nothing to send");
    transport.play();
    run(&mut mixer, &transport, &mut rx, 1, 1);
    assert!(shared.busy(), "asleep while the song plays");
    transport.pause();
    // A second at 256 frames is 173 blocks: busy through it, then not.
    run(&mut mixer, &transport, &mut rx, 2, 100);
    assert!(shared.busy(), "asleep straight after the stop, its offs maybe still to come");
    run(&mut mixer, &transport, &mut rx, 102, 100);
    assert!(!shared.busy(), "still busy a second after the stop");
}

/// What went out on the clock, as (stamp, bytes).
fn clock(got: &[OutEvent]) -> Vec<(u64, Vec<u8>)> {
    got.iter().filter(|e| e.dest == CLOCK).filter_map(|e| bytes(e).map(|b| (e.at, b))).collect()
}

fn spacing(clock: &[(u64, Vec<u8>)]) -> Vec<f64> {
    let ticks: Vec<f64> = clock.iter().filter(|(_, b)| b[0] == 0xF8).map(|(at, _)| *at as f64).collect();
    ticks.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn the_clock_ticks_every_twentieth_of_a_second_at_120_across_the_loop() {
    let (mut mixer, tx, transport, mut rx, _h) = rig(0);
    tx.send(MixerCommand::SetClockOut { on: true, always: false }).unwrap();
    transport.set_loop_range(0, Transport::PPQ * 4);
    transport.toggle_loop();
    transport.play();
    // Five seconds: two and a half times round the bar.
    let got = clock(&run(&mut mixer, &transport, &mut rx, 0, 862));
    assert_eq!(got[0].1, vec![0xFA]);
    let gaps = spacing(&got);
    let worst = gaps.iter().map(|g| (g - 20_833.333).abs()).fold(0.0, f64::max);
    // A microsecond of rounding in the stamps, no more.
    assert!(worst < 2.0, "tick spacing off by {worst:.2} us at 120 bpm");
    assert!(gaps.len() > 230);
}

#[test]
fn the_clock_follows_a_tempo_change() {
    let (mut mixer, tx, transport, mut rx, _h) = rig(0);
    let map = TempoMap::new(
        vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }, TempoPoint { tick: 3840, centibpm: 9_000, ramp: false }],
        Vec::new(),
    );
    tx.send(MixerCommand::SetTempoMap(Arc::new(map))).unwrap();
    tx.send(MixerCommand::SetClockOut { on: true, always: false }).unwrap();
    transport.play();
    let got = clock(&run(&mut mixer, &transport, &mut rx, 0, 900));
    let gaps = spacing(&got);
    // The change is on the second bar's downbeat, a clock tick: 96 ticks
    // at 120, and every one after at 90 — the block the change falls in
    // included, which is placed by the map, not by its average tempo.
    let at_120 = gaps.iter().take(96).map(|g| (g - 20_833.333).abs()).fold(0.0, f64::max);
    let at_90 = gaps.iter().skip(96).map(|g| (g - 27_777.778).abs()).fold(0.0, f64::max);
    assert!(at_120 < 2.0, "before the change: {at_120:.2} us");
    assert!(at_90 < 2.0, "from the change: {at_90:.2} us");
    assert!(gaps.len() > 150);
}

/// No clock through a count-in — a drum machine would start a bar early —
/// and Start right on the take's downbeat, which the count-in's block is
/// split at.
#[test]
fn the_count_in_sends_no_clock_and_starts_on_the_downbeat() {
    let (mut mixer, tx, transport, mut rx, _h) = rig(0);
    tx.send(MixerCommand::SetClockOut { on: true, always: false }).unwrap();
    transport.set_count_in_bars(1);
    transport.begin_count_in(false, Transport::PPQ * 4, 0);
    let mut got = Vec::new();
    let mut started = None;
    for i in 0..500 {
        got.extend(run(&mut mixer, &transport, &mut rx, i, 1));
        if started.is_none() && transport.is_playing() {
            started = Some(i);
        }
    }
    let clock = clock(&got);
    assert!(started.is_some(), "the count-in never ran out");
    assert_eq!(clock[0].1, vec![0xFA], "a tick went out before Start: {:?}", &clock[..3]);
    // One bar at 120 is two seconds: Start is stamped two seconds after the
    // count began, as heard (a block on), to well inside a block.
    let downbeat = 1_000_000.0 + block_us() + 2_000_000.0;
    let error = clock[0].0 as f64 - downbeat;
    assert!(error.abs() < block_us(), "Start {error:.0} us from the downbeat");
    assert_eq!(clock[1], (clock[0].0, vec![0xF8]), "the first tick is not on the downbeat");
}

#[test]
fn stop_and_play_from_the_middle_say_so() {
    let (mut mixer, tx, transport, mut rx, _h) = rig(0);
    tx.send(MixerCommand::SetClockOut { on: true, always: false }).unwrap();
    transport.play();
    run(&mut mixer, &transport, &mut rx, 0, 50);
    transport.pause();
    let got = clock(&run(&mut mixer, &transport, &mut rx, 50, 2));
    assert_eq!(got.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>(), vec![vec![0xFC]]);
    transport.play();
    let got = clock(&run(&mut mixer, &transport, &mut rx, 52, 30));
    assert_eq!(got[0].1[0], 0xF2, "no song position before the continue");
    assert_eq!(got[1].1, vec![0xFB]);
}
