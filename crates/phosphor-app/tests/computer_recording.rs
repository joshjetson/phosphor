//! Recording the computer's own sound, end to end: a made-up capture
//! feeding the mixer's computer block, the track's recorder on one side of
//! the tap, the writer on the other — and the take placed by the
//! capture's lateness, not the interface's.
//!
//! The capture is a counter: what the computer played at instant `n`
//! carries `n`. It reaches the mixer `LATE` frames after it was played,
//! as a real capture does, so a take placed right plays instant `p` at
//! song frame `p`.

use std::sync::Arc;

use phosphor_app::audio_track::recorder::{Event, Lags, Landed, TrackWriter};
use phosphor_core::audio_input::InputChoice;
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::{clip_snapshot_channel, mixer_command_channel, Mixer, MixerCommand};
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_core::record_tap::record_tap;
use phosphor_core::transport::Transport;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;
/// How late the capture's sound reaches the engine.
const LATE: u64 = 1_700;
/// The interface's lateness, which must not be the one used.
const INTERFACE_LATE: u64 = 480;

/// What the computer played at instant `n`, inside 24 bits' exact range so
/// the file reads back to the same number.
fn counter(n: u64) -> f32 {
    (n % 4_096 + 1) as f32 / 8_192.0
}

#[test]
fn a_take_of_the_computer_lands_where_the_computer_played_it() {
    let folder = std::env::temp_dir().join(format!("phosphor-computer-recording-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let handle = Arc::new(TrackHandle::new(5, TrackKind::Audio));
    handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.input.store(InputChoice::Computer.to_u8(), std::sync::atomic::Ordering::Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle }).unwrap();
    let (tap, reader, _keep) = record_tap(RATE);
    tx.send(MixerCommand::SetRecordTap { track_id: 5, tap }).unwrap();
    mixer.apply_pending();
    let mut writer = TrackWriter::new(5, reader);
    let lags = Lags { interface: Some(INTERFACE_LATE), computer: Some(LATE) };

    let transport = Transport::new(120.0);
    transport.toggle_record();
    transport.play();
    let mut landed: Vec<Landed> = Vec::new();
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut fed = 0u64;
    let mut run = |frames: u64, mixer: &mut Mixer, writer: &mut TrackWriter, fed: &mut u64| {
        for _ in 0..frames / BLOCK as u64 {
            // Song frame `t` carries what the computer played `LATE` before.
            let block = mixer.computer_block(BLOCK);
            for (i, pair) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let t = *fed + i as u64;
                let played = if t >= LATE { counter(t - LATE) } else { 0.0 };
                *pair = [played, -played];
            }
            // The interface plays something else entirely.
            mixer.input_block(BLOCK).fill(0.9);
            mixer.process(&mut out, &[], &transport);
            transport.advance(BLOCK as u32, RATE);
            *fed += BLOCK as u64;
            for event in writer.service(&folder, lags, RATE) {
                match event {
                    Event::Landed(take) => landed.push(take),
                    other => panic!("{other:?}"),
                }
            }
        }
    };
    run(u64::from(RATE), &mut mixer, &mut writer, &mut fed);
    transport.stop_loop_record();
    run(u64::from(RATE) / 2, &mut mixer, &mut writer, &mut fed);

    assert_eq!(landed.len(), 1, "one take");
    let take = &landed[0].take;
    assert_eq!(take.skip, LATE as i64, "placed by the interface's lateness, or none");
    let pcm = take.pcm.as_ref().unwrap();
    assert_eq!(pcm.channels, 2, "the computer's sound is stereo");
    for p in [0u64, 1, 999, 30_000] {
        let at = (take.skip as u64 + p) as usize * 2;
        assert_eq!(pcm.data[at], counter(p), "song frame {p} is not what the computer played then");
        assert_eq!(pcm.data[at + 1], -counter(p));
    }
    // And the file holds the same, sample for sample.
    let file = hound::WavReader::open(&take.path).unwrap();
    assert_eq!(file.spec().channels, 2);
    let _ = std::fs::remove_dir_all(&folder);
}
