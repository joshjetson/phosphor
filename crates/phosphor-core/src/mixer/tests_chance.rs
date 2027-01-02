//! Chance through the whole mixer: the same song throws the same dice, each
//! time round the loop throws new ones, the first time through is what
//! [`crate::chance::plays`] says it is, and a skipped note's off never
//! reaches the instrument.

use std::sync::Mutex;

use super::tests_follow::NoteLog;
use super::*;
use crate::chance::{plays, Dice};
use crate::clip::ClipEvent;

const RATE: u32 = 48_000;
const BAR: i64 = Transport::PPQ * 4;
const SEAT: u32 = 3;

/// Sixteen sixteenths, each its own pitch, each at `chance`.
fn line(chance: u8) -> Vec<ClipEvent> {
    (0..16)
        .flat_map(|i| [ClipEvent::note_on(i * 240, 60 + i as u8, 100, chance), ClipEvent::note_off(i * 240 + 120, 60 + i as u8)])
        .collect()
}

/// One track playing `events` in a one-bar clip under a one-bar loop, and
/// what its instrument heard on each of the first `passes` times round:
/// the pitches struck, and how many strikes and releases in all.
fn play(events: Vec<ClipEvent>, passes: usize) -> (Vec<Vec<u8>>, usize, usize) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clips) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.seat.store(SEAT, std::sync::atomic::Ordering::Relaxed);
    let heard = Arc::new(Mutex::new(Vec::new()));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(NoteLog(Arc::clone(&heard))) }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BAR }).unwrap();
    tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
    mixer.apply_pending();

    let transport = Transport::new(120.0);
    transport.set_loop_range(0, BAR);
    if !transport.is_looping() {
        transport.toggle_loop();
    }
    transport.play();
    let mut out = vec![0.0f32; 512 * 2];
    let mut struck: Vec<Vec<u8>> = vec![Vec::new()];
    let (mut ons, mut offs) = (0, 0);
    loop {
        let before = transport.position_ticks();
        mixer.process(&mut out, &[], &transport);
        transport.advance(512, RATE);
        let now = transport.position_ticks();
        // The block the loop goes round in plays the next pass's first
        // notes on their own frames, after the wrap: each sixteenth's
        // pitch says its tick, and so which pass it is in.
        let wrapped = now < before;
        let mut next = Vec::new();
        for (status, note) in heard.lock().unwrap().drain(..) {
            if status != 0x90 {
                offs += 1;
                continue;
            }
            ons += 1;
            if wrapped && i64::from(note - 60) * 240 < now {
                next.push(note);
            } else {
                struck.last_mut().unwrap().push(note);
            }
        }
        if wrapped {
            if struck.len() == passes {
                // The pass after the last is not this count's.
                ons -= next.len();
                break;
            }
            struck.push(next);
        }
    }
    (struck, ons, offs)
}

/// The first time through plays exactly the notes the dice say, and the
/// next time round plays others.
#[test]
fn each_time_round_the_loop_throws_new_dice() {
    let (struck, _, _) = play(line(50), 3);
    let first_pass: Vec<u8> = (0..16)
        .filter(|&i| plays(50, Dice { seat: SEAT, pass: 0 }, i * 240, 60 + i as u8))
        .map(|i| 60 + i as u8)
        .collect();
    assert_eq!(struck[0], first_pass, "the first pass is not what the dice say");
    assert!(!struck[0].is_empty() && struck[0].len() < 16, "half the notes should play: {:?}", struck[0]);
    assert_ne!(struck[0], struck[1], "the second time round threw the same dice");
    let second_pass: Vec<u8> = (0..16)
        .filter(|&i| plays(50, Dice { seat: SEAT, pass: 1 }, i * 240, 60 + i as u8))
        .map(|i| 60 + i as u8)
        .collect();
    assert_eq!(struck[1], second_pass, "the second pass is not what its dice say");
}

/// Played again from the top, the song plays the same way.
#[test]
fn the_same_song_plays_the_same_way() {
    assert_eq!(play(line(50), 4).0, play(line(50), 4).0);
}

/// A note that does not play takes its release with it: the instrument
/// hears exactly one off for every strike.
#[test]
fn a_skipped_note_sends_no_release() {
    let (_, ons, offs) = play(line(25), 4);
    assert!(ons > 0);
    assert_eq!(ons, offs, "the instrument heard {ons} strikes and {offs} releases");
}

/// A song that leaves nothing to chance plays every note every time.
#[test]
fn a_sure_note_always_plays() {
    let (struck, ons, offs) = play(line(crate::chance::ALWAYS), 3);
    assert!(struck.iter().all(|pass| pass.len() == 16));
    assert_eq!(ons, offs);
}

/// Throwing the dice is no work for the allocator, with notes skipped and
/// played, and the loop going round.
#[test]
fn chance_playback_does_not_allocate() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clips) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BAR }).unwrap();
    tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events: line(50) }).unwrap();
    mixer.apply_pending();
    let transport = Transport::new(120.0);
    transport.set_loop_range(0, BAR);
    if !transport.is_looping() {
        transport.toggle_loop();
    }
    transport.play();
    let mut out = vec![0.0f32; 512 * 2];
    mixer.process(&mut out, &[], &transport);
    transport.advance(512, RATE);
    let allocations = crate::alloc_count::allocations_during(|| {
        // Three bars at 120: round the loop twice.
        for _ in 0..(3 * 2 * RATE as usize / 512) {
            mixer.process(&mut out, &[], &transport);
            transport.advance(512, RATE);
        }
    });
    assert_eq!(allocations, 0, "throwing the dice reached the allocator");
}
