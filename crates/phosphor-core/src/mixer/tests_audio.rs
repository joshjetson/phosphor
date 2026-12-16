//! Audio clips through the whole mixer: where a recording lands in time,
//! what happens at the loop wrap, and how its edges sound.

use super::*;
use crate::clip::ClipAudio;
use phosphor_plugin::sample::SamplePcm;

const RATE: u32 = 48_000;
/// One beat at 120 bpm, 960 ticks: half a second, 24 000 frames.
const BEAT: i64 = Transport::PPQ;
const BEAT_FRAMES: usize = 24_000;

struct Rig {
    mixer: Mixer,
    tx: Sender<MixerCommand>,
    transport: Arc<Transport>,
    _clips: Receiver<ClipSnapshot>,
}

impl Rig {
    fn new() -> Self {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, clip_rx) = clip_snapshot_channel();
        let mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
        let rig = Self { mixer, tx, transport: Arc::new(Transport::new(120.0)), _clips: clip_rx };
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Audio));
        // Unity, so the output is the recording's own samples.
        handle.config.set_volume(1.0);
        rig.tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle }).unwrap();
        rig
    }

    /// A clip of `pcm` from `start` for `length` ticks, heard from
    /// `source_start`.
    fn clip(&mut self, index: usize, start: i64, length: i64, pcm: &Arc<SamplePcm>, source_start: u64) {
        self.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: start, length_ticks: length }).unwrap();
        self.tx
            .send(MixerCommand::SetClipAudio {
                track_id: 0,
                clip_index: index,
                audio: Some(ClipAudio { pcm: Arc::clone(pcm), source_start, gain: 1.0 }),
            })
            .unwrap();
        self.mixer.apply_pending();
    }

    /// `frames` frames of the left channel, in blocks of `block`, the
    /// transport advanced after each the way the engine does.
    fn run(&mut self, frames: usize, block: usize) -> Vec<f32> {
        let mut left = Vec::with_capacity(frames);
        let mut out = vec![0.0f32; block * 2];
        while left.len() < frames {
            let n = block.min(frames - left.len());
            self.mixer.process(&mut out[..n * 2], &[], &self.transport);
            self.transport.advance(n as u32, RATE);
            left.extend(out[..n * 2].iter().step_by(2));
        }
        left
    }
}

fn mono(data: Vec<f32>, rate: f32) -> Arc<SamplePcm> {
    Arc::new(SamplePcm { data, channels: 1, sample_rate: rate })
}

/// A buffer of silence with one click in it.
fn click_at(frames: usize, at: usize) -> Arc<SamplePcm> {
    let mut data = vec![0.0; frames];
    data[at] = 0.5;
    mono(data, RATE as f32)
}

fn loudest(samples: &[f32]) -> usize {
    samples.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0
}

#[test]
fn a_clip_lands_on_the_exact_sample_its_tick_names() {
    let mut rig = Rig::new();
    rig.clip(0, BEAT, BEAT * 2, &click_at(48_000, 1_000), 0);
    rig.transport.play();
    // Blocks that do not divide the beat, so the clip starts mid-block.
    let out = rig.run(BEAT_FRAMES + 4_000, 333);
    assert_eq!(loudest(&out), BEAT_FRAMES + 1_000);
    assert!((out[BEAT_FRAMES + 1_000] - 0.5).abs() < 1e-5, "the click came out at {}", out[BEAT_FRAMES + 1_000]);
    assert!(out[..BEAT_FRAMES].iter().all(|&s| s == 0.0), "sound before the clip starts");
}

#[test]
fn starting_in_the_middle_of_a_clip_plays_from_the_middle() {
    let mut rig = Rig::new();
    // Half a beat in is 12 000 frames into the recording.
    rig.clip(0, 0, BEAT * 4, &click_at(96_000, 12_000 + 3_000), 0);
    rig.transport.set_position(BEAT / 2);
    rig.transport.play();
    let out = rig.run(6_000, 256);
    assert_eq!(loudest(&out), 3_000);
    assert!((out[3_000] - 0.5).abs() < 1e-5);
}

#[test]
fn latency_compensation_reads_past_the_head_of_the_take() {
    let mut rig = Rig::new();
    // A recording 480 frames late: the click played on the beat sits at
    // 480 in the file, and the clip skips that much.
    rig.clip(0, 0, BEAT, &click_at(24_000, 480 + 2_000), 480);
    rig.transport.play();
    let out = rig.run(4_000, 256);
    assert_eq!(loudest(&out), 2_000);
}

#[test]
fn a_recording_at_another_rate_plays_in_real_time() {
    let mut rig = Rig::new();
    // 24 kHz: frame 1 000 is 1/24 s in, which is frame 2 000 at 48 kHz.
    let mut data = vec![0.0; 24_000];
    data[1_000] = 0.5;
    rig.clip(0, 0, BEAT * 2, &mono(data, 24_000.0), 0);
    rig.transport.play();
    let out = rig.run(4_000, 256);
    assert_eq!(loudest(&out), 2_000);
    assert!((out[2_000] - 0.5).abs() < 1e-5);
}

/// A loop over one bar of a longer recording: every pass sounds exactly
/// like the first, the wrap falls inside a block, and no frame goes
/// missing or doubles at the seam.
#[test]
fn the_loop_wrap_carries_straight_on_with_no_gap() {
    let mut rig = Rig::new();
    let bar = BEAT * 4;
    let bar_frames = BEAT_FRAMES * 4;
    // A slow ramp, so a frame dropped or played twice shows as a step.
    let data: Vec<f32> = (0..bar_frames * 2).map(|i| 0.3 * (i as f32 / 3_000.0).sin()).collect();
    rig.clip(0, 0, bar * 2, &mono(data, RATE as f32), 0);
    rig.transport.set_loop_range(0, bar);
    rig.transport.toggle_loop();
    rig.transport.play();
    let out = rig.run(bar_frames * 2 + 10_000, 333);
    for i in 0..bar_frames + 10_000 {
        assert!(
            (out[i] - out[i + bar_frames]).abs() < 1e-5,
            "pass two differs from pass one at {i}: {} vs {}",
            out[i + bar_frames],
            out[i]
        );
    }
    // The seam itself is faded rather than cut: the last frame of the pass
    // and the first of the next are both near silence.
    assert!(out[bar_frames - 1].abs() < 0.01 && out[bar_frames].abs() < 0.01);
}

#[test]
fn a_stop_fades_the_sound_out_instead_of_cutting_it() {
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT * 4, &mono(vec![0.5; 96_000], RATE as f32), 0);
    rig.transport.play();
    let playing = rig.run(BEAT_FRAMES, 256);
    assert!((playing[BEAT_FRAMES - 1] - 0.5).abs() < 1e-5);
    rig.transport.stop();
    let after = rig.run(1_024, 256);
    let steps = std::iter::once(playing[BEAT_FRAMES - 1]).chain(after.iter().copied()).collect::<Vec<_>>();
    let biggest = steps.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(biggest < 0.01, "the stop stepped by {biggest}");
    assert!(after[512..].iter().all(|&s| s == 0.0), "the fade never finished");
}

#[test]
fn a_clip_with_no_recording_and_a_jump_into_one_are_both_quiet_edges() {
    let mut rig = Rig::new();
    rig.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BEAT }).unwrap();
    rig.clip(1, BEAT, BEAT * 4, &mono(vec![0.5; 200_000], RATE as f32), 0);
    rig.transport.play();
    let first = rig.run(1_000, 256);
    assert!(first.iter().all(|&s| s == 0.0), "a clip with no recording made sound");
    // A locate into the middle of the second clip fades in.
    rig.transport.set_position(BEAT * 2);
    let jumped = rig.run(1_000, 256);
    assert!(jumped[0].abs() < 0.01, "the jump started at full level: {}", jumped[0]);
    assert!((jumped[999] - 0.5).abs() < 1e-5);
}

/// Audio clips only sound on an audio track: an instrument track that was
/// somehow handed one ignores it.
#[test]
fn an_instrument_track_does_not_play_a_recording() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let transport = Transport::new(120.0);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: 0, length_ticks: BEAT }).unwrap();
    tx.send(MixerCommand::SetClipAudio {
        track_id: 0,
        clip_index: 0,
        audio: Some(ClipAudio { pcm: mono(vec![0.5; 48_000], RATE as f32), source_start: 0, gain: 1.0 }),
    })
    .unwrap();
    mixer.apply_pending();
    transport.play();
    let mut out = vec![0.0f32; 1_024];
    mixer.process(&mut out, &[], &transport);
    assert!(out.iter().all(|&s| s == 0.0));
}
