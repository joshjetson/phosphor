//! An audio track recording the computer's own sound: the engine reads
//! the capture's ring beside the interface's, each track hears only the
//! source it chose, and the take is marked as the computer's so it is
//! placed by the capture's latency rather than the interface's.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;

use super::tests_audio::Rig;
use super::*;
use crate::audio_input::InputChoice;
use crate::record_tap::TakeMark;

const RATE: u32 = 48_000;

/// Two armed tracks, one on input 1 and one on the computer: each takes
/// only its own source, through the engine's two handoffs, and the
/// computer's take is marked as the computer's.
#[test]
fn each_track_records_the_source_it_chose() {
    use crate::engine::EngineAudio;
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let config = crate::EngineConfig { buffer_size: 64, sample_rate: RATE };
    let mut engine = EngineAudio::with_mixer(&config, mixer, None, Arc::default(), Arc::new(VuLevels::new()));
    let mut readers = Vec::new();
    for (id, choice) in [(0, InputChoice::One), (1, InputChoice::Computer)] {
        let handle = Arc::new(TrackHandle::new(id, TrackKind::Audio));
        handle.config.armed.store(true, Relaxed);
        handle.config.input.store(choice.to_u8(), Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle }).unwrap();
        let (tap, reader, keep) = crate::record_tap::record_tap(RATE);
        tx.send(MixerCommand::SetRecordTap { track_id: id, tap }).unwrap();
        readers.push((reader, keep));
    }
    let (interface_handoff, takes_interface) = crossbeam_channel::bounded(1);
    let (computer_handoff, takes_computer) = crossbeam_channel::bounded(1);
    engine.take_input_from(takes_interface);
    engine.take_computer_from(takes_computer);
    let (mut mic, receiver, _) = crate::audio_input::input_ring(RATE);
    interface_handoff.send(receiver).unwrap();
    // The computer's ring without its cushion, so the first block reads.
    let (mut computer, receiver, _) = crate::audio_input::input_ring(RATE);
    computer_handoff.send(receiver).unwrap();

    let transport = Transport::new(120.0);
    transport.play();
    transport.toggle_record();
    mic.push(&[0.25; 64], 1, Duration::ZERO);
    computer.push(&[0.5, -0.5].repeat(64), 2, Duration::ZERO);
    let mut out = vec![0.0f32; 128];
    engine.process(&mut out, &transport);

    let mut got = vec![0.0f32; 128];
    let (mic_take, _) = &mut readers[0];
    assert!(matches!(mic_take.pop_mark(), Some(TakeMark::Start { computer: false, channels: 1, .. })));
    assert_eq!(mic_take.read(&mut got), 64);
    assert!(got.iter().all(|&s| s == 0.25), "the mic track took {:?}", &got[..4]);
    let (computer_take, _) = &mut readers[1];
    assert!(matches!(computer_take.pop_mark(), Some(TakeMark::Start { computer: true, channels: 2, .. })));
    assert_eq!(computer_take.read(&mut got), 64);
    assert!(got.as_chunks::<2>().0.iter().all(|f| *f == [0.5, -0.5]), "the computer track took {:?}", &got[..4]);
}

/// The computer's sound meters on its track and is heard only when the
/// track monitors; with no capture running, a track on the computer hears
/// and records silence rather than the interface.
#[test]
fn the_computer_is_metered_and_heard_only_when_monitored() {
    let mut rig = Rig::new();
    rig.mixer.apply_pending();
    let handle = rig.mixer.tracks[0].handle.clone();
    handle.config.armed.store(true, Relaxed);
    handle.config.input.store(InputChoice::Computer.to_u8(), Relaxed);
    handle.config.monitor.store(false, Relaxed);
    let mut out = vec![0.0f32; 128];
    rig.mixer.input_block(64).fill(0.75);
    rig.mixer.process(&mut out, &[], &rig.transport);
    assert!(out.iter().all(|&s| s == 0.0), "a track on the computer heard the interface");
    rig.mixer.computer_block(64).fill(0.5);
    rig.mixer.process(&mut out, &[], &rig.transport);
    assert!(out.iter().all(|&s| s == 0.0), "heard with monitoring off");
    assert!((handle.input_vu.get().0 - 0.5).abs() < 1e-6, "the computer's sound was not metered");
    handle.config.monitor.store(true, Relaxed);
    rig.mixer.computer_block(64).fill(0.5);
    rig.mixer.process(&mut out, &[], &rig.transport);
    assert!(out.iter().any(|&s| s > 0.1), "not heard with monitoring on");
}
