//! A key held while the player selects another track: its release, its
//! pressure and the pedal go where the strike went, through the whole
//! mixer, with nothing allocated on the way. See [`super::live_held`].

use std::sync::atomic::Ordering::Relaxed;

use super::tests::setup_mixer;
use super::tests_pressure::{EventLog, Heard};
use super::*;
use phosphor_midi::message::MidiMessage;

fn msg(bytes: [u8; 3]) -> MidiMessage {
    MidiMessage::from_bytes(&bytes).unwrap()
}

type Rig = (Mixer, Arc<Transport>, [Arc<TrackHandle>; 2], [Heard; 2]);

/// Two instrument tracks, each an [`EventLog`], neither the live target.
fn two_tracks() -> Rig {
    tracks_with(None)
}

/// The same, with `fx` in the first track's MIDI rack.
fn tracks_with(fx: Option<Box<dyn crate::midi_fx::MidiEffect>>) -> Rig {
    let (mut mixer, tx, _clips, transport) = setup_mixer();
    let mut handles = Vec::new();
    let mut logs = Vec::new();
    for id in 0..2 {
        let handle = Arc::new(TrackHandle::new(id, TrackKind::Instrument));
        let (log, heard) = EventLog::new();
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::clone(&handle) }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(log) }).unwrap();
        handles.push(handle);
        logs.push(heard);
    }
    if let Some(fx) = fx {
        tx.send(MixerCommand::AddMidiFx { track_id: 0, slot: 0, fx }).unwrap();
    }
    let mut out = vec![0.0f32; 512];
    mixer.process(&mut out, &[], &transport);
    (mixer, transport, handles.try_into().unwrap(), logs.try_into().unwrap())
}

/// Select track `at`, or none — a return, the master, a group — the way
/// the front end does: the one live flag moves.
fn select(handles: &[Arc<TrackHandle>; 2], at: Option<usize>) {
    for (i, h) in handles.iter().enumerate() {
        h.config.midi_active.store(Some(i) == at, Relaxed);
    }
}

fn heard(log: &Heard) -> Vec<(u8, u8, u8)> {
    log.lock().unwrap().clone()
}

/// The owner's report: a held key, a return selected, the key released.
/// The instrument that took the strike takes the release; nothing else
/// hears it.
#[test]
fn a_key_released_after_selecting_a_return_ends_on_the_track_it_struck() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100])], &transport);
    select(&handles, None);
    let allocations = crate::alloc_count::allocations_during(|| {
        mixer.process(&mut out, &[msg([0x80, 60, 0])], &transport);
    });
    assert_eq!(allocations, 0, "routing a release reached the allocator");
    assert_eq!(heard(&logs[0]), [(0x90, 60, 100), (0x80, 60, 0)], "the struck track never heard its release");
    assert!(heard(&logs[1]).is_empty());
}

/// Held notes keep sounding where they started; new presses go to the
/// new track; each release goes home.
#[test]
fn new_presses_go_to_the_new_track_and_each_release_goes_home() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100])], &transport);
    select(&handles, Some(1));
    mixer.process(&mut out, &[msg([0x90, 64, 90])], &transport);
    mixer.process(&mut out, &[msg([0x80, 60, 0]), msg([0x90, 64, 0])], &transport);
    assert_eq!(heard(&logs[0]), [(0x90, 60, 100), (0x80, 60, 0)]);
    assert_eq!(heard(&logs[1]), [(0x90, 64, 90), (0x90, 64, 0)]);
}

/// A key's pressure follows its note; the pedal lifts where it went down,
/// and one pressed after the move is the new track's alone.
#[test]
fn pressure_follows_the_note_and_the_pedal_lifts_where_it_went_down() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100]), msg([0xB0, 64, 127])], &transport);
    select(&handles, Some(1));
    mixer.process(&mut out, &[msg([0xA0, 60, 70]), msg([0x80, 60, 0]), msg([0xB0, 64, 0])], &transport);
    mixer.process(&mut out, &[msg([0xB0, 64, 127])], &transport);
    assert_eq!(heard(&logs[0]), [(0x90, 60, 100), (0xB0, 64, 127), (0xA0, 60, 70), (0x80, 60, 0), (0xB0, 64, 0)]);
    assert_eq!(heard(&logs[1]), [(0xB0, 64, 0), (0xB0, 64, 127)]);
}

/// A bend goes to the target only. A track left bent keeps its bend
/// through the release tail, and has it put back to centre when it is
/// selected again, ahead of the first note played there.
#[test]
fn a_bent_release_tail_keeps_its_bend_until_the_track_is_selected_again() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100]), msg([0xE0, 0, 0x70])], &transport);
    select(&handles, Some(1));
    mixer.process(&mut out, &[msg([0xE0, 0, 0x50])], &transport);
    mixer.process(&mut out, &[msg([0x80, 60, 0])], &transport);
    for _ in 0..8 {
        mixer.process(&mut out, &[], &transport);
    }
    assert_eq!(
        heard(&logs[0]),
        [(0x90, 60, 100), (0xE0, 0, 0x70), (0x80, 60, 0)],
        "the release tail lost its bend"
    );
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 62, 100])], &transport);
    assert_eq!(heard(&logs[0])[3..], [(0xE0, 0x00, 0x40), (0x90, 62, 100)], "A was found bent");
    assert_eq!(heard(&logs[1]), [(0xE0, 0, 0x50)]);
}

/// The pedal down on A, B selected and played, the pedal lifted: B's
/// note was never held by A's pedal, and the lift reaches both.
#[test]
fn a_pedal_from_the_old_track_holds_only_its_notes_and_lifts_on_both() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100]), msg([0xB0, 64, 127]), msg([0x80, 60, 0])], &transport);
    select(&handles, Some(1));
    mixer.process(&mut out, &[msg([0x90, 64, 90]), msg([0x80, 64, 0])], &transport);
    mixer.process(&mut out, &[msg([0xB0, 64, 0])], &transport);
    assert_eq!(heard(&logs[0]), [(0x90, 60, 100), (0xB0, 64, 127), (0x80, 60, 0), (0xB0, 64, 0)]);
    assert_eq!(heard(&logs[1]), [(0x90, 64, 90), (0x80, 64, 0), (0xB0, 64, 0)]);
}

/// A chord device on the struck track hears the release too, so the notes
/// it made from the key all end — not only the key's own.
#[test]
fn a_chord_device_on_the_struck_track_lets_go_of_every_note_it_made() {
    let (mut mixer, transport, handles, logs) = tracks_with(Some(Box::new(crate::midi_fx::ChordDevice::new())));
    let mut out = vec![0.0f32; 512];
    // Below the device's split, where a key names a chord.
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 48, 100])], &transport);
    select(&handles, None);
    mixer.process(&mut out, &[msg([0x80, 48, 0])], &transport);
    for _ in 0..4 {
        mixer.process(&mut out, &[], &transport);
    }
    let mut sounding = std::collections::BTreeSet::new();
    let mut struck = 0;
    for (status, key, velocity) in heard(&logs[0]) {
        match status & 0xF0 {
            0x90 if velocity > 0 => {
                struck += 1;
                sounding.insert(key);
            }
            0x80 | 0x90 => {
                sounding.remove(&key);
            }
            _ => {}
        }
    }
    assert!(struck > 1, "the chord device made no chord, so this proves nothing");
    assert!(sounding.is_empty(), "notes the chord device made were left hanging: {sounding:?}");
}

/// The panic forgets the book: a key coming up after it reaches nothing.
#[test]
fn the_panic_forgets_the_held_keys() {
    let (mut mixer, transport, handles, logs) = two_tracks();
    let mut out = vec![0.0f32; 512];
    select(&handles, Some(0));
    mixer.process(&mut out, &[msg([0x90, 60, 100])], &transport);
    assert!(!mixer.panic());
    select(&handles, None);
    mixer.process(&mut out, &[msg([0x80, 60, 0])], &transport);
    assert_eq!(heard(&logs[0]), [(0x90, 60, 100)]);
}
