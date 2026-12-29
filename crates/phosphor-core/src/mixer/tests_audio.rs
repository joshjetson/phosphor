//! Audio clips through the whole mixer: where a recording lands in time,
//! what happens at the loop wrap, and how its edges sound.

use super::*;
use crate::clip::ClipAudio;
use phosphor_plugin::sample::SamplePcm;

pub(super) const RATE: u32 = 48_000;
/// One beat at 120 bpm, 960 ticks: half a second, 24 000 frames.
pub(super) const BEAT: i64 = Transport::PPQ;
pub(super) const BEAT_FRAMES: usize = 24_000;

/// One audio track at unity, played through the whole mixer — shared with
/// the fades' tests.
pub(super) struct Rig {
    pub(super) mixer: Mixer,
    pub(super) tx: Sender<MixerCommand>,
    pub(super) transport: Arc<Transport>,
    _clips: Takes,
}

impl Rig {
    pub(super) fn new() -> Self {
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
    pub(super) fn clip(&mut self, index: usize, start: i64, length: i64, pcm: &Arc<SamplePcm>, source_start: i64) {
        self.tx.send(MixerCommand::CreateClip { track_id: 0, start_tick: start, length_ticks: length }).unwrap();
        self.tx
            .send(MixerCommand::SetClipAudio {
                track_id: 0,
                clip_index: index,
                audio: Some(ClipAudio::plain(Arc::clone(pcm), source_start, 1.0)),
            })
            .unwrap();
        self.mixer.apply_pending();
    }

    /// `frames` frames of the left channel, in blocks of `block`, the
    /// transport advanced after each the way the engine does.
    pub(super) fn run(&mut self, frames: usize, block: usize) -> Vec<f32> {
        let mut left = Vec::with_capacity(frames);
        let mut out = vec![0.0f32; block * 2];
        while left.len() < frames {
            let n = block.min(frames - left.len());
            self.mixer.process(&mut out[..n * 2], &[], &self.transport);
            self.transport.advance_on(n as u32, RATE, self.mixer.tempo_map());
            left.extend(out[..n * 2].iter().step_by(2));
        }
        left
    }
}

/// 120 bpm for the first bar, then 60: the second bar lasts four seconds.
fn slowing() -> crate::tempo_map::TempoMap {
    use crate::tempo_map::{MeterPoint, Signature, TempoMap, TempoPoint};
    TempoMap::new(
        vec![
            TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
            TempoPoint { tick: BEAT * 4, centibpm: 6_000, ramp: false },
        ],
        vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
    )
}

/// A clip starts on its tick wherever the tempo map puts that tick, and
/// then plays in real time: a recording is never stretched by a change in
/// the tempo under it.
#[test]
fn across_a_tempo_change_a_clip_starts_on_its_bar_and_plays_unstretched() {
    let mut rig = Rig::new();
    rig.tx.send(MixerCommand::SetTempoMap(Arc::new(slowing()))).unwrap();
    // A clip from beat 3 of bar 1 (one second in) with a click two seconds
    // into it — after the change to 60 — and one from beat 2 of bar 2
    // (three seconds in: two at 120, one beat at 60).
    rig.clip(0, BEAT * 2, BEAT * 4, &click_at(200_000, 96_000), 0);
    rig.clip(1, BEAT * 5, BEAT * 4, &click_at(200_000, 1_000), 0);
    rig.transport.play();
    let out = rig.run(160_000, 333);
    let peaks: Vec<usize> = out.iter().enumerate().filter(|(_, s)| s.abs() > 0.4).map(|(i, _)| i).collect();
    assert_eq!(peaks, vec![48_000 + 96_000, 144_000 + 1_000]);
}

/// A loop over a tempo change wraps on the transport's own frame: every
/// pass sounds the same, at the tempo the loop starts in.
#[test]
fn a_loop_across_a_tempo_change_carries_straight_on() {
    let mut rig = Rig::new();
    rig.tx.send(MixerCommand::SetTempoMap(Arc::new(slowing()))).unwrap();
    // Two bars: two seconds at 120, then four at 60.
    let pass = 6 * RATE as usize;
    let data: Vec<f32> = (0..pass * 2).map(|i| 0.3 * (i as f32 / 3_000.0).sin()).collect();
    rig.clip(0, 0, BEAT * 8, &mono(data, RATE as f32), 0);
    rig.transport.set_loop_range(0, BEAT * 8);
    rig.transport.toggle_loop();
    rig.transport.play();
    let out = rig.run(pass * 2 + 10_000, 333);
    for i in 0..pass + 10_000 {
        assert!((out[i] - out[i + pass]).abs() < 1e-5, "pass two differs from pass one at {i}");
    }
}

pub(super) fn mono(data: Vec<f32>, rate: f32) -> Arc<SamplePcm> {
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

/// Two clips the razor cut from one recording play it straight through:
/// no fade at the cut, every frame where it was. Butted clips that do not
/// carry on from the same frame keep their fades — a jump in the sound is
/// an edge.
#[test]
fn a_razor_cut_plays_through_and_any_other_butt_joint_fades() {
    let data: Vec<f32> = (0..BEAT_FRAMES * 4).map(|i| 0.3 * (i as f32 / 3_000.0).sin() + 0.4).collect();
    let pcm = mono(data, RATE as f32);
    let mut whole = Rig::new();
    whole.clip(0, 0, BEAT * 4, &pcm, 0);
    whole.transport.play();
    let heard = whole.run(BEAT_FRAMES * 3, 333);

    let mut cut = Rig::new();
    cut.clip(0, 0, BEAT, &pcm, 0);
    cut.clip(1, BEAT, BEAT * 3, &pcm, BEAT_FRAMES as i64);
    cut.transport.play();
    let out = cut.run(BEAT_FRAMES * 3, 333);
    let differs = heard.iter().zip(&out).position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(differs, None, "the cut is heard");

    let mut jump = Rig::new();
    jump.clip(0, 0, BEAT, &pcm, 0);
    jump.clip(1, BEAT, BEAT * 3, &pcm, BEAT_FRAMES as i64 + 5_000);
    jump.transport.play();
    let out = jump.run(BEAT_FRAMES * 2, 333);
    assert!(out[BEAT_FRAMES - 1].abs() < 0.01 && out[BEAT_FRAMES].abs() < 0.01, "a jump in the sound was not faded");
}

/// A razor cut on the loop's end is a cut after all: the wrap jumps back
/// rather than carrying on into the next piece, so the piece before it
/// fades out as any clip's end does.
#[test]
fn a_razor_cut_on_the_loop_end_still_fades() {
    let data: Vec<f32> = (0..BEAT_FRAMES * 4).map(|i| 0.3 * (i as f32 / 3_000.0).sin() + 0.4).collect();
    let pcm = mono(data, RATE as f32);
    let mut rig = Rig::new();
    rig.clip(0, 0, BEAT, &pcm, 0);
    rig.clip(1, BEAT, BEAT * 3, &pcm, BEAT_FRAMES as i64);
    rig.transport.set_loop_range(0, BEAT);
    rig.transport.toggle_loop();
    rig.transport.play();
    let out = rig.run(BEAT_FRAMES + 100, 333);
    assert!(out[BEAT_FRAMES - 1].abs() < 0.01, "the loop's end at the cut did not fade: {}", out[BEAT_FRAMES - 1]);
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
        audio: Some(ClipAudio::plain(mono(vec![0.5; 48_000], RATE as f32), 0, 1.0)),
    })
    .unwrap();
    mixer.apply_pending();
    transport.play();
    let mut out = vec![0.0f32; 1_024];
    mixer.process(&mut out, &[], &transport);
    assert!(out.iter().all(|&s| s == 0.0));
}

// ── The input ──

/// One block of input on input 1 (`a`) and input 2 (`b`), through the
/// mixer the way the engine hands it over.
fn feed(rig: &mut Rig, a: f32, b: f32, frames: usize) -> Vec<f32> {
    let block = rig.mixer.input_block(frames);
    for pair in block.as_chunks_mut::<2>().0 {
        pair[0] = a;
        pair[1] = b;
    }
    let mut out = vec![0.0f32; frames * 2];
    rig.mixer.process(&mut out, &[], &rig.transport);
    out
}

/// Armed and monitoring, the track plays its input through its strip; the
/// meter reads it armed or not; disarmed or monitoring off, nothing of it
/// is heard.
#[test]
fn an_armed_audio_track_hears_its_input_and_always_meters_it() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut rig = Rig::new();
    rig.mixer.apply_pending();
    let handle = rig.mixer.tracks[0].handle.clone();

    let quiet = feed(&mut rig, 0.25, 0.5, 64);
    assert!(quiet.iter().all(|&s| s == 0.0), "a disarmed track was heard");
    assert!((handle.input_vu.get().0 - 0.25).abs() < 1e-6, "the input meter did not read");

    handle.config.armed.store(true, Relaxed);
    let heard = feed(&mut rig, 0.25, 0.5, 64);
    assert!((heard[0] - 0.25).abs() < 1e-6 && (heard[1] - 0.25).abs() < 1e-6, "input 1 is heard in the middle");

    handle.config.input.store(crate::audio_input::InputChoice::Stereo.to_u8(), Relaxed);
    let stereo = feed(&mut rig, 0.25, 0.5, 64);
    assert!((stereo[0] - 0.25).abs() < 1e-6 && (stereo[1] - 0.5).abs() < 1e-6, "the pair is not left and right");

    handle.config.monitor.store(false, Relaxed);
    let off = feed(&mut rig, 0.25, 0.5, 64);
    assert!(off.iter().all(|&s| s == 0.0), "monitoring off was heard");
    assert!(!handle.input_clipped.load(Relaxed));
    feed(&mut rig, 1.0, 0.0, 64);
    assert!(handle.input_clipped.load(Relaxed), "a full-scale input did not light the clip");
}

/// A block nobody filled has no input: a render, or an engine with no
/// interface, never hears the last block's input again.
#[test]
fn input_is_good_for_one_block_only() {
    let mut rig = Rig::new();
    rig.mixer.apply_pending();
    let handle = rig.mixer.tracks[0].handle.clone();
    handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    feed(&mut rig, 0.25, 0.25, 64);
    let mut out = vec![0.0f32; 128];
    rig.mixer.process(&mut out, &[], &rig.transport);
    assert!(out.iter().all(|&s| s == 0.0), "a stale block of input was heard again");
}

#[test]
fn the_test_tone_sounds_in_both_speakers_until_it_is_turned_off() {
    let mut rig = Rig::new();
    rig.tx.send(MixerCommand::SetTestTone { on: true }).unwrap();
    rig.mixer.apply_pending();
    let mut out = vec![0.0f32; 2_048];
    rig.mixer.process(&mut out, &[], &rig.transport);
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((0.1..0.13).contains(&peak), "the tone peaked at {peak}");
    assert!(out.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
    rig.tx.send(MixerCommand::SetTestTone { on: false }).unwrap();
    rig.mixer.apply_pending();
    rig.mixer.process(&mut out, &[], &rig.transport);
    assert!(out.iter().all(|&s| s == 0.0));
}

/// The engine takes the input once it is handed over, and from then on a
/// block of it each block: what is pushed in on input 1 is what an armed
/// track plays.
#[test]
fn the_engine_takes_its_input_from_the_handoff() {
    use crate::engine::EngineAudio;
    use std::time::Duration;
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let config = crate::EngineConfig { buffer_size: 64, sample_rate: RATE };
    let mut engine = EngineAudio::with_mixer(&config, mixer, None, Arc::default(), Arc::new(VuLevels::new()));
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Audio));
    handle.config.set_volume(1.0);
    handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle }).unwrap();
    let (handoff, takes) = crossbeam_channel::bounded(1);
    engine.take_input_from(takes);
    let transport = Transport::new(120.0);

    let mut out = vec![0.0f32; 128];
    engine.process(&mut out, &transport);
    assert!(out.iter().all(|&s| s == 0.0), "sound with no input");

    let (mut sender, receiver, status) = crate::audio_input::input_ring(RATE);
    handoff.send(receiver).unwrap();
    sender.push(&[0.125; 64], 1, Duration::ZERO);
    engine.process(&mut out, &transport);
    assert!(out.iter().all(|&s| (s - 0.125).abs() < 1e-6), "the input was not heard: {:?}", &out[..4]);
    assert_eq!(status.underruns.load(std::sync::atomic::Ordering::Relaxed), 0);
}

/// A track on in4 of a four-input interface records input 4, and only it.
#[test]
fn a_track_records_the_fourth_input_of_a_wide_interface() {
    use std::sync::atomic::Ordering::Relaxed;
    let mut rig = Rig::new();
    let (tap, mut reader, _keep) = crate::record_tap::record_tap(RATE);
    rig.tx.send(MixerCommand::SetRecordTap { track_id: 0, tap }).unwrap();
    rig.mixer.apply_pending();
    let handle = rig.mixer.tracks[0].handle.clone();
    handle.config.armed.store(true, Relaxed);
    handle.config.input.store(crate::audio_input::InputChoice::from_u8(4).to_u8(), Relaxed);
    rig.mixer.set_input_width(4);
    rig.transport.play();
    rig.transport.toggle_record();
    let block = rig.mixer.input_block(64);
    for frame in block.as_chunks_mut::<4>().0 {
        frame.copy_from_slice(&[0.1, 0.2, 0.3, 0.4]);
    }
    let mut out = vec![0.0f32; 128];
    rig.mixer.process(&mut out, &[], &rig.transport);
    let mut got = vec![0.0f32; 128];
    let frames = reader.read(&mut got);
    assert_eq!(frames, 64, "the take did not get the block");
    assert!(got.iter().all(|&s| (s - 0.4).abs() < 1e-6), "in4 recorded {:?}", &got[..4]);
}

/// Another device chosen while the engine runs: its ring takes the old
/// one's place in the next block, four inputs wide, without the audio
/// thread allocating or freeing — the old ring goes back to be dropped
/// elsewhere — and an armed track on in3 hears the new device's input 3.
#[test]
fn a_newly_chosen_input_takes_the_old_ones_place() {
    use crate::audio_input::{wide_input_ring, InputChoice};
    use crate::engine::EngineAudio;
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::Duration;
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let (retire_tx, retired) = crossbeam_channel::bounded(64);
    mixer.retire_into(retire_tx);
    let config = crate::EngineConfig { buffer_size: 64, sample_rate: RATE };
    let mut engine = EngineAudio::with_mixer(&config, mixer, None, Arc::default(), Arc::new(VuLevels::new()));
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Audio));
    handle.config.set_volume(1.0);
    handle.config.armed.store(true, Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle: Arc::clone(&handle) }).unwrap();
    let (handoff, takes) = crossbeam_channel::bounded(1);
    engine.take_input_from(takes);
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 128];

    // The laptop's microphone first, on input 1.
    let (mut laptop, receiver, _) = crate::audio_input::input_ring(RATE);
    handoff.send(receiver).unwrap();
    laptop.push(&[0.125; 64], 1, Duration::ZERO);
    engine.process(&mut out, &transport);
    assert!((out[0] - 0.125).abs() < 1e-6);

    // Then a four-input interface, the track listening to its input 3.
    handle.config.input.store(InputChoice::from_u8(3).to_u8(), Relaxed);
    let (mut interface, receiver, status) = wide_input_ring(RATE, 4);
    handoff.send(receiver).unwrap();
    let frames: Vec<f32> = (0..64).flat_map(|_| [0.1, 0.2, 0.3, 0.4]).collect();
    interface.push(&frames, 4, Duration::ZERO);
    let freed = crate::alloc_count::frees_during(|| {
        let allocated = crate::alloc_count::allocations_during(|| engine.process(&mut out, &transport));
        assert_eq!(allocated, 0, "the switch allocated on the audio thread");
    });
    assert_eq!(freed, 0, "the old ring was freed on the audio thread");
    assert!(out.iter().all(|&s| (s - 0.3).abs() < 1e-6), "in3 did not hear input 3: {:?}", &out[..4]);
    assert!(matches!(retired.try_recv(), Ok(Retired::Input(_))), "the old input did not come back to be dropped");
    let (three, four) = status.meters[1].get();
    assert!((three - 0.3).abs() < 1e-6 && (four - 0.4).abs() < 1e-6, "the card's meters for 3 and 4: {three} {four}");
}
