//! A recorded pass handed on from the audio thread: it plays from its
//! first tick on the very next time round, with nothing allocated in the
//! callback, and a pass the front end has not read yet is never lost.

use super::takes::take_channel;
use super::tests::make_note_on;
use super::tests_pressure::{armed_log, Heard};
use super::*;
use phosphor_midi::message::MidiMessage;

const RATE: u32 = 44_100;
const BLOCK: usize = 256;
const BAR: i64 = Transport::PPQ * 4;

/// An armed track recording into a one-bar loop, its takes on a channel
/// with room for `room`.
fn rig(room: usize) -> (Mixer, Sender<MixerCommand>, Takes, Transport, Heard) {
    let (tx, rx) = mixer_command_channel();
    let (take_tx, takes) = take_channel(room);
    let mixer = Mixer::new(rx, Arc::new(VuLevels::new()), take_tx, RATE, BLOCK);
    let heard = armed_log(&tx);
    let transport = Transport::new(120.0);
    transport.set_loop_range(0, BAR);
    if !transport.is_looping() {
        transport.toggle_loop();
    }
    (mixer, tx, takes, transport, heard)
}

fn off(note: u8) -> MidiMessage {
    MidiMessage::from_bytes(&[0x80, note, 0]).unwrap()
}

/// Play one pass of the loop, striking `note` on its downbeat and letting
/// it go a beat later; returns once the transport has gone round, so the
/// next block is the new pass's first.
fn play_pass(mixer: &mut Mixer, transport: &Transport, note: u8) {
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut block = 0;
    loop {
        let midi = match block {
            0 => vec![make_note_on(note, 100)],
            80 => vec![off(note)],
            _ => Vec::new(),
        };
        let before = transport.position_ticks();
        mixer.process(&mut out, &midi, transport);
        transport.advance(BLOCK as u32, RATE);
        block += 1;
        if transport.position_ticks() < before {
            return;
        }
    }
}

/// The pass that just ended plays its downbeat on the next pass's first
/// frame — in the block the loop wraps in, before the front end has so
/// much as read it — and that block reaches the allocator not once.
#[test]
fn a_loop_take_plays_its_downbeat_on_the_next_pass_without_allocating() {
    let (mut mixer, tx, takes, transport, heard) = rig(64);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport); // the commands applied
    transport.play();
    transport.toggle_record();
    // The pass, struck on its downbeat and let go a beat later, up to the
    // block the loop goes round in.
    let mut block = 0;
    while transport.frames_for_ticks(BAR - transport.position_ticks(), RATE) > BLOCK as u64 {
        let midi = match block {
            0 => vec![make_note_on(60, 100)],
            80 => vec![off(60)],
            _ => Vec::new(),
        };
        mixer.process(&mut out, &midi, &transport);
        transport.advance(BLOCK as u32, RATE);
        block += 1;
    }
    heard.lock().unwrap().clear();

    let allocations = crate::alloc_count::allocations_during(|| mixer.process(&mut out, &[], &transport));
    transport.advance(BLOCK as u32, RATE);
    assert_eq!(allocations, 0, "the wrap reached the allocator");
    assert!(transport.position_ticks() < BAR / 4, "the block did not go round the loop");
    let first = heard.lock().unwrap().first().copied();
    assert_eq!(first, Some((0x90, 60, 100)), "the take's downbeat was not played as the loop went round");

    // And the front end gets the take, committed, from what was played.
    let snap = takes.try_recv().expect("the take never arrived");
    assert_eq!(snap.notes.len(), 1);
    assert_eq!((snap.notes[0].note, snap.notes[0].start_tick), (60, 0));
    // Its lists come back for the passes after it.
    let before = mixer.clip_tx.spares();
    mixer.process(&mut out, &[], &transport);
    assert_eq!(mixer.clip_tx.spares(), before + 2, "the lists the take came in were not sent back");
    drop(tx);
}

/// With the front end not reading, passes wait on the audio thread for
/// room on the channel; with the spare lists gone, a pass carries on into
/// the next rather than end; nothing played is lost, and everything
/// arrives in the order played once the front end reads again.
#[test]
fn passes_the_front_end_has_not_read_wait_and_arrive_in_order() {
    let (mut mixer, _tx, takes, transport, _heard) = rig(1);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport);
    transport.play();
    transport.toggle_record();
    for note in [60, 62, 64] {
        play_pass(&mut mixer, &transport, note);
    }
    // Stopped on the next pass's first block: the last take is handed on.
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    assert!(mixer.clip_tx.waiting() > 0, "a take that found the channel full was not kept");

    let mut notes = Vec::new();
    for _ in 0..8 {
        while let Ok(snap) = takes.try_recv() {
            notes.push(snap.notes.iter().map(|n| n.note).collect::<Vec<_>>());
        }
        mixer.process(&mut out, &[], &transport);
    }
    assert_eq!(notes, vec![vec![60], vec![62], vec![64]], "a pass was lost or arrived out of order");
    assert_eq!(mixer.clip_tx.waiting(), 0);
}

/// Every received take, committed, as the notes of each.
fn received(mixer: &mut Mixer, takes: &Takes, transport: &Transport) -> Vec<(usize, Vec<u8>)> {
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut got = Vec::new();
    for _ in 0..8 {
        while let Ok(snap) = takes.try_recv() {
            got.push((snap.track_id, snap.notes.iter().map(|n| n.note).collect()));
        }
        mixer.process(&mut out, &[], transport);
    }
    got
}

/// One keyboard layered onto four armed tracks, stopped by a panic and
/// by the stop key with the front end not reading, and started again at
/// once each time: every track records every take.
#[test]
fn stopping_many_recording_tracks_at_once_loses_nothing() {
    let (tx, rx) = mixer_command_channel();
    let (take_tx, takes) = take_channel(64);
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), take_tx, RATE, BLOCK);
    for id in 0..4 {
        super::tests::add_armed_synth(&tx, id);
    }
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport);
    transport.play();
    transport.toggle_record();
    for (round, note) in [60u8, 62, 64].into_iter().enumerate() {
        mixer.process(&mut out, &[make_note_on(note, 100)], &transport);
        transport.advance(BLOCK as u32, RATE);
        mixer.process(&mut out, &[off(note)], &transport);
        transport.advance(BLOCK as u32, RATE);
        if round == 0 {
            mixer.panic();
        } else {
            transport.toggle_record(); // stop recording…
            mixer.process(&mut out, &[], &transport);
            transport.toggle_record(); // …and straight back in
        }
    }
    let got = received(&mut mixer, &takes, &transport);
    for id in 0..4 {
        let mine: Vec<Vec<u8>> = got.iter().filter(|(t, _)| *t == id).map(|(_, n)| n.clone()).collect();
        assert_eq!(mine, vec![vec![60], vec![62], vec![64]], "track {id} lost a take");
    }
    assert!(takes.starved().is_none(), "a recorder ran out of room");
}

/// With the front end not reading, the spare lists run out: a loop pass
/// with none to go on into is marked and carried on, landing as a take of
/// its own; a stop then leaves the recorder with no list, and recording
/// straight away says so in words rather than lose the take unannounced —
/// and records again the moment a list comes home.
#[test]
fn running_out_of_spares_carries_passes_on_and_says_so() {
    let (mut mixer, _tx, takes, transport, _heard) = rig(64);
    let mut out = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut out, &[], &transport);
    transport.play();
    transport.toggle_record();
    let played = [60u8, 62, 64, 65, 67, 69, 71];
    for note in played {
        play_pass(&mut mixer, &transport, note);
    }
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    assert_eq!(mixer.clip_tx.spares(), 0, "the test did not run the spares out");

    // Straight back in, with nothing come home: the player is told.
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    assert_eq!(takes.starved(), Some(0), "recording with no room went unannounced");

    let notes: Vec<Vec<u8>> = received(&mut mixer, &takes, &transport).into_iter().map(|(_, n)| n).collect();
    let want: Vec<Vec<u8>> = played.iter().map(|&n| vec![n]).collect();
    assert_eq!(notes, want, "a carried-on pass was lost, merged or out of order");

    // The lists have come home: the recorder took one back and records.
    play_pass(&mut mixer, &transport, 72);
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    let after: Vec<Vec<u8>> = received(&mut mixer, &takes, &transport).into_iter().map(|(_, n)| n).collect();
    assert!(after.contains(&vec![72]), "recording did not resume once a list came home: {after:?}");
}
