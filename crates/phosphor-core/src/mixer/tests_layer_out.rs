//! A Dream patch's hardware layer out to its synth: its notes on its own
//! port and channel, split from the keys a built-in layer plays, and let
//! go of when the track is muted.

use super::tests::{apply_all, setup_mixer};
use super::*;
use crate::clip::ClipEvent;
use crate::dream::{index, DreamHost, Field, LayerSet, LayerSpec};
use phosphor_midi::out::{ring, OutEvent, OutKind, OutRx};

const RATE: u32 = 44_100;
const FRAMES: usize = 256;

/// Track 0 a Dream Synth: a hardware layer on port 2, channel 4, under C4,
/// and nothing above; a clip playing C3 and C5.
fn rig() -> (Mixer, Arc<Transport>, OutRx, Arc<TrackHandle>) {
    let (mut mixer, tx, _takes, transport) = setup_mixer();
    let (out, rx) = ring();
    tx.send(MixerCommand::SetMidiOut(out)).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: handle.clone() }).unwrap();
    let route = MidiRoute { port: 2, channel: 3, latency_us: 0 };
    let patch = LayerSet::new(vec![LayerSpec { plugin: None, panel: Vec::new(), route: Some(route) }]);
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(DreamHost::new(Some(Box::new(patch)))) }).unwrap();
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: index(0, Field::High), value: Field::High.encode(59) }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: Transport::PPQ * 4 }).unwrap();
    let q = Transport::PPQ;
    tx.send(MixerCommand::UpdateClip {
        track_id: 0,
        clip_index: 0,
        events: vec![
            ClipEvent::new(0, 0x90, 48, 100),
            ClipEvent::new(0, 0x90, 72, 100),
            ClipEvent::new(q, 0x80, 48, 0),
            ClipEvent::new(q, 0x80, 72, 0),
        ],
    })
    .unwrap();
    apply_all(&mut mixer);
    (mixer, transport, rx, handle)
}

fn run(mixer: &mut Mixer, transport: &Transport, rx: &mut OutRx, blocks: usize) -> Vec<OutEvent> {
    let mut output = vec![0.0f32; FRAMES * 2];
    let mut got = Vec::new();
    for i in 0..blocks {
        let now = 1_000_000 + (i as f64 * FRAMES as f64 * 1e6 / f64::from(RATE)) as u64;
        mixer.process_at(&mut output, &[], transport, now);
        transport.advance_on(FRAMES as u32, RATE, mixer.tempo_map());
        while let Some(e) = rx.pop() {
            got.push(e);
        }
    }
    got
}

fn notes(got: &[OutEvent]) -> Vec<(u8, Vec<u8>)> {
    got.iter()
        .filter_map(|e| match e.kind {
            OutKind::Bytes { len, bytes } => Some((e.dest, bytes[..usize::from(len)].to_vec())),
            _ => None,
        })
        .collect()
}

/// The layer's keys go out on its port and channel; the key above its
/// zone goes nowhere.
#[test]
fn a_hardware_layer_plays_its_keys_on_its_own_port() {
    let (mut mixer, transport, mut rx, _h) = rig();
    transport.play();
    // A beat at 120 is 86 blocks of 256.
    let got = notes(&run(&mut mixer, &transport, &mut rx, 120));
    assert_eq!(got, vec![(2, vec![0x93, 48, 100]), (2, vec![0x83, 48, 0])], "{got:?}");
}

/// Muted mid-note: the synth is told to let go of the layer's own note,
/// once — never the whole channel, which an external-synth track on the
/// same port and channel may be playing.
#[test]
fn a_muted_dream_track_lets_go_of_its_own_notes_only() {
    let (mut mixer, transport, mut rx, handle) = rig();
    transport.play();
    run(&mut mixer, &transport, &mut rx, 2);
    handle.config.muted.store(true, std::sync::atomic::Ordering::Relaxed);
    let got = run(&mut mixer, &transport, &mut rx, 4);
    assert_eq!(notes(&got), vec![(2, vec![0x83, 48, 0])], "{got:?}");
    assert!(!got.iter().any(|e| matches!(e.kind, OutKind::Release { .. })), "the whole channel was let go: {got:?}");
}
