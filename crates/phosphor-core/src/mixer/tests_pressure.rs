//! A key's own pressure through the whole mixer: played live into the
//! armed track's instrument, recorded onto the note it pressed, and played
//! back after that note's strike — with nothing allocated on the way.

use std::sync::Mutex;

use super::tests::{make_note_on, setup_mixer};
use super::*;
use crate::clip::ClipEvent;
use phosphor_midi::message::MidiMessage;

const BAR: i64 = Transport::PPQ * 4;

/// What an [`EventLog`] heard: (status, data1, data2), in order.
pub(super) type Heard = Arc<Mutex<Vec<(u8, u8, u8)>>>;

/// An instrument that writes down every event it hears, into room made
/// before the test starts, so hearing allocates nothing.
pub(super) struct EventLog(Heard);

/// An instrument that plays nothing and allocates nothing as it does.
pub(super) fn silent() -> EventLog {
    EventLog::new().0
}

impl EventLog {
    pub(super) fn new() -> (Self, Heard) {
        let heard = Arc::new(Mutex::new(Vec::with_capacity(4096)));
        // Taken once here: the first lock of a mutex may set it up.
        heard.lock().unwrap().clear();
        (Self(Arc::clone(&heard)), heard)
    }
}

impl phosphor_plugin::Plugin for EventLog {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "EventLog".into(),
            version: "0".into(),
            author: "test".into(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _sample_rate: f64, _max_buffer_size: usize) {}
    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi: &[MidiEvent]) {
        let mut log = self.0.lock().unwrap();
        for e in midi {
            if log.len() < log.capacity() {
                log.push((e.status, e.data1, e.data2));
            }
        }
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

/// An armed track playing an [`EventLog`].
pub(super) fn armed_log(tx: &Sender<MixerCommand>) -> Heard {
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    let (log, heard) = EventLog::new();
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(log) }).unwrap();
    heard
}

fn pressure(note: u8, value: u8) -> MidiMessage {
    MidiMessage::from_bytes(&[0xA0, note, value]).unwrap()
}

/// Played live, a key's pressure reaches the armed track's instrument,
/// after the strike it presses.
#[test]
fn live_key_pressure_reaches_the_armed_instrument() {
    let (mut mixer, tx, _clips, transport) = setup_mixer();
    let heard = armed_log(&tx);
    let mut out = vec![0.0f32; 512];
    mixer.process(&mut out, &[make_note_on(60, 100), pressure(60, 77)], &transport);
    let heard = heard.lock().unwrap().clone();
    let on = heard.iter().position(|e| *e == (0x90, 60, 100)).expect("the strike never arrived");
    let pressed = heard.iter().position(|e| *e == (0xA0, 60, 77)).expect("the key's pressure never arrived");
    assert!(pressed > on, "the pressure arrived before the strike it presses");
}

/// Recorded, a key's pressure comes back to the screen on the note it
/// pressed.
#[test]
fn recorded_key_pressure_lands_on_its_note() {
    let (mut mixer, tx, clips, transport) = setup_mixer();
    let _heard = armed_log(&tx);
    transport.play();
    transport.toggle_record();
    let mut out = vec![0.0f32; 512];
    mixer.process(&mut out, &[make_note_on(64, 100), pressure(64, 40)], &transport);
    // Further on than the recorder's pressure quantum, so a second point.
    transport.advance(256 * 8, 44_100);
    mixer.process(&mut out, &[pressure(64, 90)], &transport);
    transport.advance(256, 44_100);
    mixer.process(&mut out, &[MidiMessage::from_bytes(&[0x80, 64, 0]).unwrap()], &transport);
    transport.toggle_record();
    mixer.process(&mut out, &[], &transport);
    let snap = clips.try_recv().expect("the take made no clip");
    assert_eq!(snap.notes.len(), 1);
    let values: Vec<u8> = snap.notes[0].pressure.points().iter().map(|p| p.1).collect();
    assert_eq!(values, vec![40, 90], "the note lost the pressure played into it");
    assert!(snap.controls.is_empty(), "the pressure was kept apart from its note");
}

/// A clip's pressure plays after its note's strike, at its tick, and the
/// blocks that play it reach the allocator not once.
#[test]
fn clip_pressure_plays_after_the_strike_and_allocates_nothing() {
    let (mut mixer, tx, _clips, transport) = setup_mixer();
    let heard = armed_log(&tx);
    let events = vec![
        ClipEvent::note_on(0, 60, 100, crate::chance::ALWAYS),
        ClipEvent::new(0, 0xA0, 60, 30),
        ClipEvent::new(480, 0xA0, 60, 100),
        ClipEvent::note_off(960, 60),
    ];
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BAR }).unwrap();
    tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
    let mut out = vec![0.0f32; 512];
    // Commands applied, and anything first-use done, before the count.
    mixer.process(&mut out, &[], &transport);
    transport.play();
    let allocations = crate::alloc_count::allocations_during(|| {
        for _ in 0..200 {
            mixer.process(&mut out, &[], &transport);
            transport.advance(256, 44_100);
        }
    });
    assert_eq!(allocations, 0, "playing a key's pressure reached the allocator");
    let heard: Vec<_> = heard.lock().unwrap().iter().copied().filter(|e| e.0 & 0xF0 != 0xB0).collect();
    assert_eq!(heard, vec![(0x90, 60, 100), (0xA0, 60, 30), (0xA0, 60, 100), (0x80, 60, 0)]);
}
