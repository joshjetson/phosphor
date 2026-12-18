//! The chordulator through the whole mixer: what the instrument hears from
//! the keys, what the recorder keeps, and what the panel is told.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

use super::tests_follow::NoteLog;
use super::*;
use crate::midi_fx::{Chordulator, Heard};
use phosphor_midi::message::{MidiMessage, MidiMessageType};

const RATE: u32 = 48_000;

fn key(on: bool, note: u8) -> MidiMessage {
    let (status, message_type) = if on {
        (0x90, MidiMessageType::NoteOn { channel: 0, note, velocity: 100 })
    } else {
        (0x80, MidiMessageType::NoteOff { channel: 0, note, velocity: 0 })
    };
    MidiMessage { received_micros: None, message_type, raw: [status, note, if on { 100 } else { 0 }], len: 3 }
}

/// Both hands on the keys of an armed, recording track with a chordulator:
/// the instrument hears the right hand fitted, the take keeps both hands as
/// played, and the track's handle names the chord for the panel.
#[test]
fn the_take_keeps_both_hands_as_played() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, clips) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, Relaxed);
    handle.config.armed.store(true, Relaxed);
    let heard = Arc::new(Mutex::new(Vec::new()));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::clone(&handle) }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(NoteLog(Arc::clone(&heard))) }).unwrap();
    let mut fx = Chordulator::new();
    crate::midi_fx::MidiEffect::set_parameter(&mut fx, 1, 1.0);
    tx.send(MixerCommand::AddMidiFx { track_id: 0, slot: 0, fx: Box::new(fx) }).unwrap();
    mixer.apply_pending();
    let transport = Arc::new(Transport::new(120.0));
    let mut block = |midi: &[MidiMessage]| {
        let mut out = vec![0.0f32; 512 * 2];
        mixer.process(&mut out, midi, &transport);
        if transport.is_playing() {
            transport.advance(512, RATE);
        }
    };
    transport.play();
    transport.toggle_record();
    // A minor in the left hand, D in the right with it: D goes to C (a tie
    // between C and E goes down).
    block(&[key(true, 57), key(true, 48), key(true, 52), key(true, 62)]);
    let (chord, lifted) = Heard::from_bits(handle.left_hand.load(Relaxed)).expect("the panel was told nothing");
    assert_eq!((chord.root, chord.bass, lifted), (9, 0, false), "Am over C");
    block(&[key(false, 62), key(false, 57), key(false, 48), key(false, 52)]);
    assert!(Heard::from_bits(handle.left_hand.load(Relaxed)).unwrap().1, "held, once the hand is up");
    transport.toggle_record();
    block(&[]);
    let mut ons: Vec<u8> = heard.lock().unwrap().iter().filter(|&&(s, _)| s == 0x90).map(|&(_, p)| p).collect();
    ons.sort_unstable();
    assert_eq!(ons, vec![48, 52, 57, 60], "the instrument heard the right hand fitted");
    let take = clips.try_recv().expect("the take was not committed");
    let mut kept: Vec<u8> = take.notes.iter().map(|n| n.note).collect();
    kept.sort_unstable();
    assert_eq!(kept, vec![48, 52, 57, 62], "the take keeps both hands as played");
}
