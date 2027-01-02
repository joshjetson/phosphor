//! Loops shorter than a beat, through the whole mixer: a sixteenth looped
//! strikes its note on every pass, on time, at any tempo, and a recording
//! looped that small goes round without a click.

use super::tests::apply_all;
use super::tests_audio::{mono, Rig, BEAT_FRAMES, RATE as AUDIO_RATE};
use super::*;
use crate::clip::ClipEvent;
use phosphor_midi::out::{ring, OutKind};

const SIXTEENTH: i64 = Transport::PPQ / 4;
const RATE: u32 = 44_100;

/// The note-ons a track routed to a hardware port plays while the
/// transport loops `loop_range` at `bpm` for `seconds`, with a note struck
/// at `note_at`, in blocks of 256 frames: when each went, in microseconds.
fn strikes(bpm: f64, loop_range: (i64, i64), note_at: i64, seconds: f64) -> Vec<u64> {
    strikes_in(256, bpm, loop_range, note_at, seconds)
}

/// [`strikes`] in blocks of `frames`.
fn strikes_in(frames: usize, bpm: f64, loop_range: (i64, i64), note_at: i64, seconds: f64) -> Vec<u64> {
    const FRAMES: usize = 4096;
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _takes) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, FRAMES);
    let transport = Transport::new(120.0);
    let (out, mut rx) = ring();
    tx.send(MixerCommand::SetMidiOut(out)).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetMidiRoute { track_id: 0, route: Some(MidiRoute { port: 1, channel: 0, latency_us: 0 }) }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: Transport::PPQ * 16 }).unwrap();
    let events = vec![ClipEvent::new(note_at, 0x90, 38, 100), ClipEvent::new(note_at + SIXTEENTH / 2, 0x80, 38, 0)];
    tx.send(MixerCommand::UpdateClip { track_id: 0, clip_index: 0, events }).unwrap();
    apply_all(&mut mixer);
    transport.set_tempo(bpm);
    transport.set_loop_range(loop_range.0, loop_range.1);
    transport.toggle_loop();
    transport.set_position(loop_range.0);
    transport.play();
    let block_us = frames as f64 * 1e6 / f64::from(RATE);
    let mut output = vec![0.0f32; frames * 2];
    let mut ons = Vec::new();
    let blocks = (seconds * f64::from(RATE) / frames as f64) as usize;
    for i in 0..blocks {
        mixer.process_at(&mut output, &[], &transport, 1_000_000 + (i as f64 * block_us) as u64);
        transport.advance_on(frames as u32, RATE, mixer.tempo_map());
        while let Some(e) = rx.pop() {
            if let OutKind::Bytes { len: 3, bytes } = e.kind {
                if bytes[0] == 0x90 && bytes[2] > 0 {
                    ons.push(e.at);
                }
            }
        }
    }
    ons
}

/// A sixteenth looped — at the song's start and in the middle of a bar —
/// strikes once a pass, every pass, a sixteenth apart to within a tick
/// and a frame, at slow, odd and fast tempos alike: the block that goes
/// round the loop is played as two (see `loop_split`), so the loop's
/// first note is not left for the next block — up to a whole buffer late,
/// a flam a sixteenth looped makes plain.
#[test]
fn a_sixteenth_loop_strikes_every_pass_at_any_tempo() {
    for bpm in [60.0, 97.5, 120.0, 174.0, 240.0] {
        for start in [0, 7 * SIXTEENTH] {
            let seconds = 4.0;
            let ons = strikes(bpm, (start, start + SIXTEENTH), start, seconds);
            let pass_us = 60e6 / bpm / 4.0;
            let expected = (seconds * 1e6 / pass_us) as usize;
            assert!(ons.len().abs_diff(expected) <= 1, "{bpm} bpm from {start}: {} strikes, not {expected}", ons.len());
            // The engine places a note to its tick — under a millisecond at
            // these tempos — and a tick to its frame.
            let slack = 1e6 / f64::from(RATE) + 60e6 / bpm / Transport::PPQ as f64 + 1.0;
            for pair in ons.windows(2) {
                let gap = (pair[1] - pair[0]) as f64;
                assert!((gap - pass_us).abs() <= slack, "{bpm} bpm: strikes {gap} us apart, not {pass_us}");
            }
            // And nothing drifts: the last strike is where the first says.
            let drift = (ons[ons.len() - 1] - ons[0]) as f64 - pass_us * (ons.len() - 1) as f64;
            assert!(drift.abs() <= slack, "{bpm} bpm: the loop drifted {drift} us over {} passes", ons.len() - 1);
        }
    }
}

/// A thirty-second looped with a buffer longer than the loop — 2048 and
/// 4096 frames, at 120 and 240 bpm — goes round several times in one
/// block, and every time round strikes, on time: each wrap in the block
/// is a cut of its own.
#[test]
fn a_loop_shorter_than_the_buffer_strikes_every_pass() {
    let thirty_second = Transport::PPQ / 8;
    for frames in [2048, 4096] {
        for bpm in [120.0, 240.0] {
            let seconds = 4.0;
            let ons = strikes_in(frames, bpm, (0, thirty_second), 0, seconds);
            let pass_us = 60e6 / bpm / 8.0;
            let expected = (seconds * 1e6 / pass_us) as usize;
            assert!(ons.len().abs_diff(expected) <= 2, "{frames} frames, {bpm} bpm: {} strikes, not {expected}", ons.len());
            let slack = 1e6 / f64::from(RATE) + 60e6 / bpm / Transport::PPQ as f64 + 1.0;
            for pair in ons.windows(2) {
                let gap = (pair[1] - pair[0]) as f64;
                assert!((gap - pass_us).abs() <= slack, "{frames} frames, {bpm} bpm: strikes {gap} us apart, not {pass_us}");
            }
        }
    }
}

/// A sixteenth of a recording looped goes round without a click: every
/// pass plays as the first did, and at the seam the sound is faded out
/// and in rather than cut, so no step from one frame to the next is
/// bigger than the tone's own — at 90, 120 and 180 bpm, and for a
/// thirty-second at 180.
#[test]
fn a_sixteenth_loop_of_a_recording_never_clicks() {
    let hz = 220.0f32;
    let tone: Vec<f32> = (0..BEAT_FRAMES * 16).map(|i| 0.5 * (i as f32 * hz * std::f32::consts::TAU / AUDIO_RATE as f32).sin()).collect();
    // The tone's own biggest step between two frames.
    let natural = 0.5 * hz * std::f32::consts::TAU / AUDIO_RATE as f32;
    for (bpm, len) in [(90.0, SIXTEENTH), (120.0, SIXTEENTH), (180.0, SIXTEENTH), (180.0, SIXTEENTH / 2)] {
        let mut rig = Rig::new();
        rig.clip(0, 0, Transport::PPQ * 8, &mono(tone.clone(), AUDIO_RATE as f32), 0);
        let start = 5 * SIXTEENTH;
        rig.transport.set_tempo(bpm);
        rig.transport.set_loop_range(start, start + len);
        rig.transport.toggle_loop();
        rig.transport.set_position(start);
        rig.transport.play();
        let pass = (len as f64 / Transport::PPQ as f64 * 60.0 / bpm * f64::from(AUDIO_RATE)).round() as usize;
        let out = rig.run(pass * 12, 333);
        let jump = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(jump <= natural * 1.5, "{bpm} bpm, {len} ticks: a step of {jump} at a seam (the tone's own is {natural})");
        assert!(out.iter().any(|s| s.abs() > 0.2), "{bpm} bpm: the loop is silent");
        // Pass three plays as pass two did, frame for frame.
        for i in 0..pass {
            let (a, b) = (out[pass + i], out[2 * pass + i]);
            assert!((a - b).abs() < 1e-3, "{bpm} bpm: pass three differs at {i}: {a} vs {b}");
        }
    }
}
