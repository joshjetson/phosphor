//! Chord follow through the whole mixer: what the instrument hears from a
//! clip and from the keys, what the recorder keeps, and that a note is
//! closed on the pitch it opened across a chord change.

use std::sync::Mutex;

use super::*;
use crate::chord_map::{ChordMap, ChordTones};
use crate::clip::ClipEvent;
use crate::midi_fx::Follow;
use phosphor_midi::message::{MidiMessage, MidiMessageType};

const RATE: u32 = 48_000;
const BAR: i64 = Transport::PPQ * 4;
const IONIAN: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// An instrument that writes down every note event it is handed.
struct NoteLog(Arc<Mutex<Vec<(u8, u8)>>>);

impl phosphor_plugin::Plugin for NoteLog {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "NoteLog".into(),
            version: "0".into(),
            author: "test".into(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _sample_rate: f64, _max_buffer_size: usize) {}
    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi: &[MidiEvent]) {
        let mut log = self.0.lock().unwrap();
        log.extend(midi.iter().filter(|e| matches!(e.status & 0xF0, 0x80 | 0x90)).map(|e| (e.status & 0xF0, e.data1)));
        for ch in outputs.iter_mut() {
            ch.fill(0.0);
        }
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _index: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _index: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _index: usize, _value: f32) {}
    fn reset(&mut self) {}
}

struct Rig {
    mixer: Mixer,
    tx: Sender<MixerCommand>,
    transport: Arc<Transport>,
    clips: Receiver<ClipSnapshot>,
    handle: Arc<TrackHandle>,
    heard: Arc<Mutex<Vec<(u8, u8)>>>,
}

impl Rig {
    /// One instrument track following `mode`, over C for a bar then F.
    fn new(mode: Follow) -> Self {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, clip_rx) = clip_snapshot_channel();
        let mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.follow.store(mode.to_u8(), std::sync::atomic::Ordering::Relaxed);
        handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        let heard = Arc::new(Mutex::new(Vec::new()));
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::clone(&handle) }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(NoteLog(Arc::clone(&heard))) })
            .unwrap();
        let c = ChordTones::new(0, 0, &[0, 4, 7], &IONIAN);
        let f = ChordTones::new(5, 5, &[0, 4, 7], &IONIAN);
        tx.send(MixerCommand::SetChordMap(Arc::new(ChordMap::new(vec![(0, Some(c)), (BAR, Some(f))])))).unwrap();
        let mut rig = Self { mixer, tx, transport: Arc::new(Transport::new(120.0)), clips: clip_rx, handle, heard };
        rig.mixer.apply_pending();
        rig
    }

    fn block(&mut self, midi: &[MidiMessage]) {
        let mut out = vec![0.0f32; 512 * 2];
        self.mixer.process(&mut out, midi, &self.transport);
        if self.transport.is_playing() {
            self.transport.advance(512, RATE);
        }
    }

    fn heard(&self) -> Vec<(u8, u8)> {
        self.heard.lock().unwrap().clone()
    }
}

fn key(on: bool, note: u8) -> MidiMessage {
    let (status, message_type) = if on {
        (0x90, MidiMessageType::NoteOn { channel: 0, note, velocity: 100 })
    } else {
        (0x80, MidiMessageType::NoteOff { channel: 0, note, velocity: 0 })
    };
    MidiMessage { received_micros: None, message_type, raw: [status, note, if on { 100 } else { 0 }], len: 3 }
}

/// A clip's E held from bar 1 into bar 2 is heard as E and closed as E;
/// the same E struck in bar 2 is heard as F — notes follow the chord they
/// start under, and every off closes the pitch its on opened.
#[test]
fn a_clip_follows_the_chord_each_note_starts_under() {
    let mut rig = Rig::new(Follow::Chords);
    let events = vec![
        ClipEvent { tick: 0, status: 0x90, data1: 64, data2: 100 },
        ClipEvent { tick: BAR + 480, status: 0x80, data1: 64, data2: 0 },
        ClipEvent { tick: BAR + 960, status: 0x90, data1: 64, data2: 100 },
        ClipEvent { tick: BAR + 1440, status: 0x80, data1: 64, data2: 0 },
    ];
    rig.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: 2 * BAR }).unwrap();
    rig.tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
    rig.mixer.apply_pending();
    rig.transport.play();
    // Two bars at 120 bpm: four seconds.
    for _ in 0..(4 * RATE as usize / 512 + 1) {
        rig.block(&[]);
    }
    assert_eq!(rig.heard(), vec![(0x90, 64), (0x80, 64), (0x90, 65), (0x80, 65)]);
}

/// The keys follow too, and the recorder keeps what was played — so a take
/// re-follows whatever the chord track says tomorrow.
#[test]
fn the_keys_follow_and_the_take_keeps_what_was_played() {
    let mut rig = Rig::new(Follow::Chords);
    rig.handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    rig.transport.play();
    rig.transport.toggle_record();
    rig.block(&[key(true, 62)]);
    rig.block(&[key(false, 62)]);
    rig.transport.toggle_record();
    rig.block(&[]);
    assert_eq!(rig.heard(), vec![(0x90, 60), (0x80, 60)], "D under C is heard as C");
    let take = rig.clips.try_recv().expect("the take was not committed");
    assert_eq!(take.notes.iter().map(|n| n.note).collect::<Vec<_>>(), vec![62], "the take stored the bent note");
}

/// Following off and nothing held: the stage is skipped, notes pass as
/// played.
#[test]
fn off_plays_what_was_played() {
    let mut rig = Rig::new(Follow::Off);
    rig.block(&[key(true, 62), key(false, 62)]);
    assert_eq!(rig.heard(), vec![(0x90, 62), (0x80, 62)]);
}

/// A stop under a held, followed note closes the pitch it opened.
#[test]
fn a_stop_closes_followed_notes() {
    let mut rig = Rig::new(Follow::Chords);
    rig.transport.play();
    rig.block(&[key(true, 65)]);
    rig.transport.pause();
    rig.block(&[]);
    rig.block(&[]);
    assert_eq!(rig.heard(), vec![(0x90, 64), (0x80, 64)], "the held E was not closed at the stop");
}
