//! Notes into an insert: a slot that plays to another track's notes hears
//! exactly the events that track's instrument is handed, at the same
//! frames, whatever latency that track's own inserts have; a slot on an
//! audio track that plays to its own keys hears the keyboard while the
//! track is the one it reaches, and nothing otherwise.

use std::sync::{Arc, Mutex};

use super::tests::make_note_on;
use super::*;
use crate::fx::{Effect, FxContext, NotesFrom};

/// Events written down: frame, status, key.
type Events = Vec<(u32, u8, u8)>;
type Log = Arc<Mutex<Events>>;

/// An instrument that writes down the events it is handed.
struct Keeps(Log);

impl Plugin for Keeps {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "keeps".into(),
            version: String::new(),
            author: String::new(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], events: &[MidiEvent]) {
        outputs.iter_mut().for_each(|o| o.fill(0.0));
        self.0.lock().unwrap().extend(events.iter().map(|e| (e.sample_offset, e.status, e.data1)));
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
}

/// An insert that plays to notes from `from` and writes down what it hears
/// — or, built `late`, an insert that only says it is late.
struct Hears {
    from: Option<NotesFrom>,
    log: Log,
    late: usize,
}

impl Effect for Hears {
    fn name(&self) -> &'static str {
        "hears"
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, left: &mut [f32], _: &mut [f32], ctx: &FxContext<'_>) {
        self.log.lock().unwrap().extend(ctx.notes.within(left.len()).map(|(f, e)| (f as u32, e.status, e.data1)));
    }
    fn reset(&mut self) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<crate::fx::FxParamInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn notes_from(&self) -> Option<NotesFrom> {
        self.from
    }
    fn latency(&self) -> usize {
        self.late
    }
}

fn log() -> Log {
    Arc::new(Mutex::new(Vec::new()))
}

/// A mixer with an instrument track 0 that keeps its events behind a late
/// insert, and track 1 of `kind` with an insert hearing notes `from`,
/// keyed to track 0: what track 0's instrument was handed and what the
/// insert heard, over a block with `live` keys played to the track the
/// keyboard reaches, `target`.
fn run(kind: TrackKind, from: NotesFrom, target: usize) -> (Events, Events) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 256);
    let (source, heard) = (log(), log());
    for (id, kind) in [(0, TrackKind::Instrument), (1, kind)] {
        let handle = Arc::new(TrackHandle::new(id, kind));
        handle.config.midi_active.store(id == target, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind, handle }).unwrap();
    }
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(Keeps(Arc::clone(&source))) }).unwrap();
    let late = Hears { from: None, log: log(), late: 300 };
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(late) }).unwrap();
    let hears = Hears { from: Some(from), log: Arc::clone(&heard), late: 0 };
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(1), slot: 0, effect: Box::new(hears) }).unwrap();
    tx.send(MixerCommand::SetKeySource { track_id: 1, slot: 0, source: Some(0) }).unwrap();
    mixer.apply_pending();
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 256 * 2];
    mixer.process(&mut out, &[make_note_on(60, 100), make_note_on(64, 90)], &transport);
    let (source, heard) = (source.lock().unwrap().clone(), heard.lock().unwrap().clone());
    (source, heard)
}

/// **The notes another track plays, exactly**: keyed to track 0, whose
/// own insert is 300 frames late, the insert hears what its instrument
/// was handed — the same events at the same frames.
#[test]
fn a_slot_hears_another_tracks_notes_as_its_instrument_does() {
    let (source, heard) = run(TrackKind::Audio, NotesFrom::Key, 0);
    assert!(source.iter().any(|e| e.2 == 60) && source.iter().any(|e| e.2 == 64), "the keys reached track 0: {source:?}");
    assert_eq!(heard, source, "the insert heard what the instrument was handed, frame for frame");
    let (_, off) = run(TrackKind::Audio, NotesFrom::Off, 0);
    assert!(off.is_empty(), "off hears nothing: {off:?}");
}

/// **Its own keys, on an audio track**: an insert playing to its own
/// track's keys hears the keyboard while the track is the one it reaches,
/// and nothing while another track is.
#[test]
fn an_audio_track_hears_its_own_keys_while_they_reach_it() {
    let (source, heard) = run(TrackKind::Audio, NotesFrom::Own, 1);
    assert!(source.is_empty(), "the keys went to the audio track, not track 0");
    let notes: Vec<u8> = heard.iter().filter(|e| e.1 & 0xF0 == 0x90).map(|e| e.2).collect();
    assert_eq!(notes, vec![60, 64]);
    let (_, elsewhere) = run(TrackKind::Audio, NotesFrom::Own, 0);
    assert!(elsewhere.is_empty(), "the keyboard on another track: nothing heard, {elsewhere:?}");
}
