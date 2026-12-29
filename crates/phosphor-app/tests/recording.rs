//! Recording an audio track, end to end with a fed input: the mixer's
//! recorder on one side of the tap, the writer on the other, the takes on
//! disk and on the timeline.
//!
//! The input is a counter — frame `n` of the stream carries `n` — so every
//! frame of every take says exactly where in the stream it came from.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use phosphor_app::audio_track::recorder::{Event, Landed, TrackWriter};
use phosphor_app::state::{NavState, Placed, TrackState};
use phosphor_core::engine::VuLevels;
use phosphor_core::mixer::{clip_snapshot_channel, mixer_command_channel, Mixer, MixerCommand};
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_core::record_tap::record_tap;
use phosphor_core::transport::Transport;

const RATE: u32 = 48_000;
const BLOCK: usize = 333;
/// One bar at 120 bpm: two seconds.
const BAR_FRAMES: u64 = 96_000;
const BAR: i64 = Transport::PPQ * 4;
const LATENCY: u64 = 480;

/// The value the counter input carries at stream frame `n`, kept inside
/// 24 bits' exact range so the file reads back to the same number.
fn counter(n: u64) -> f32 {
    (n % 4_096) as f32 / 8_192.0
}

struct Rig {
    mixer: Mixer,
    tx: crossbeam_channel::Sender<MixerCommand>,
    transport: Transport,
    writer: TrackWriter,
    folder: PathBuf,
    /// Frames fed so far.
    fed: u64,
    landed: Vec<Landed>,
    /// The latency the writer is told, `None` while "not measured yet".
    latency: Option<u64>,
    /// Whether the writer is reading: a stalled one is a disk that cannot
    /// keep up.
    reading: bool,
    /// What the writer said besides landing takes.
    failed: Vec<String>,
    lost_frames: u64,
    /// The device's rate.
    rate: u32,
}

impl Rig {
    fn new(tag: &str) -> Self {
        Self::at(tag, 120.0, RATE)
    }

    /// A rig at `bpm`, its device at `rate`.
    fn at(tag: &str, bpm: f64, rate: u32) -> Self {
        let folder = std::env::temp_dir().join(format!("phosphor-recording-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, _clip_rx) = clip_snapshot_channel();
        let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, rate, 512, 1);
        let handle = Arc::new(TrackHandle::new(3, TrackKind::Audio));
        handle.config.armed.store(true, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Audio, handle }).unwrap();
        let (tap, reader, _keep) = record_tap(rate);
        tx.send(MixerCommand::SetRecordTap { track_id: 3, tap }).unwrap();
        mixer.apply_pending();
        let transport = Transport::new(bpm);
        transport.set_loop_range(0, BAR);
        transport.toggle_loop();
        Self {
            mixer,
            tx,
            transport,
            writer: TrackWriter::new(3, reader),
            folder,
            fed: 0,
            landed: Vec::new(),
            latency: Some(LATENCY),
            reading: true,
            failed: Vec::new(),
            lost_frames: 0,
            rate,
        }
    }

    /// `frames` of the counter through the mixer, the writer reading as
    /// it goes the way its thread would.
    fn run(&mut self, frames: u64) {
        let mut out = vec![0.0f32; BLOCK * 2];
        let mut left = frames;
        while left > 0 {
            let n = (left as usize).min(BLOCK);
            let input = self.mixer.input_block(n);
            for (i, pair) in input.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                pair[0] = counter(self.fed + i as u64);
                pair[1] = -1.0;
            }
            self.mixer.process(&mut out[..n * 2], &[], &self.transport);
            self.transport.advance(n as u32, self.rate);
            self.fed += n as u64;
            left -= n as u64;
            self.service();
        }
    }

    fn service(&mut self) {
        if !self.reading {
            return;
        }
        for event in self.writer.service(&self.folder, self.latency, self.rate) {
            match event {
                Event::Landed(landed) => self.landed.push(landed),
                Event::Failed { reason, .. } => self.failed.push(reason),
                Event::Lost { frames, marks, .. } => {
                    assert_eq!(marks, 0, "a take boundary was lost");
                    self.lost_frames += frames;
                }
            }
        }
    }

    fn record(&mut self) {
        self.transport.toggle_record();
        self.transport.play();
    }

    fn stop(&mut self) {
        self.transport.stop_loop_record();
        // The tail: a quarter second more input, for the end of the take.
        self.run(u64::from(self.rate) / 4);
    }
}

/// The frames a take holds, as stream frame numbers read back from the
/// counter.
fn frames_of(landed: &Landed) -> Vec<f32> {
    landed.take.pcm.as_ref().unwrap().data.clone()
}

fn assert_carries(landed: &Landed, from: u64, frames: u64) {
    let data = frames_of(landed);
    assert_eq!(data.len() as u64, frames, "the take is not the frames it was fed");
    for (i, &s) in data.iter().enumerate() {
        let want = counter(from + i as u64);
        assert!(s == want, "frame {i} of the take is {s}, the stream had {want} there");
    }
}

fn wav_of(path: &Path) -> Vec<f32> {
    let reader = hound::WavReader::open(path).unwrap();
    assert_eq!((reader.spec().bits_per_sample, reader.spec().channels), (24, 1));
    reader.into_samples::<i32>().map(|s| s.unwrap() as f32 / 8_388_608.0).collect()
}

/// Two whole passes of a one-bar loop and part of a third: three takes,
/// each exactly the frames fed while it was the pass — and the round trip
/// past its end — written as 24-bit files, and stacked on one clip.
#[test]
fn loop_passes_land_as_takes_holding_exactly_what_was_fed() {
    let mut rig = Rig::new("passes");
    rig.record();
    rig.run(BAR_FRAMES * 2 + BAR_FRAMES / 2);
    rig.stop();

    assert_eq!(rig.landed.len(), 3, "three passes, three takes");
    for (pass, landed) in rig.landed.iter().enumerate() {
        assert_eq!(landed.start_tick, 0, "pass {pass} did not start at the loop's top");
        assert_eq!(landed.take.skip, LATENCY as i64, "the take's delay was not recorded");
    }
    // Each pass ends where the next begins, plus the delay its end
    // arrives late by: the passes overlap by exactly the round trip.
    assert_carries(&rig.landed[0], 0, BAR_FRAMES + LATENCY);
    assert_carries(&rig.landed[1], BAR_FRAMES, BAR_FRAMES + LATENCY);
    assert_carries(&rig.landed[2], BAR_FRAMES * 2, BAR_FRAMES / 2 + LATENCY);

    // On disk, whole, 24-bit, under the recorder's own names — no `.part`.
    let names: Vec<String> = rig.landed.iter().map(|l| l.take.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["audio-1.wav", "audio-2.wav", "audio-3.wav"]);
    for landed in &rig.landed {
        let back = wav_of(&landed.take.path);
        let memory = frames_of(landed);
        assert_eq!(back.len(), memory.len());
        assert!(back.iter().zip(&memory).all(|(a, b)| (a - b).abs() < 1e-6), "the file is not the take");
    }
    assert!(std::fs::read_dir(&rig.folder).unwrap().all(|e| !e.unwrap().path().to_string_lossy().ends_with(".part")));

    // On the timeline: one comp, a bar long, three takes, the newest on
    // top, each heard from past its delay — the half pass playing the half
    // bar it was recorded on, and the whole pass before it the rest.
    let mut track = TrackState::new("vox", 0, true, TrackKind::Audio, Vec::new());
    track.mixer_id = Some(3);
    let mut nav = NavState::new(vec![track]);
    let placed: Vec<_> = rig.landed.iter().map(|l| nav.receive_audio_take(l.clone()).unwrap().1).collect();
    assert_eq!(placed, [Placed::New(0), Placed::Stacked(0), Placed::Stacked(0)]);
    let clips = &nav.tracks[0].clips;
    let comp = phosphor_app::state::comp::Comp::of(clips, 0, &nav.tempo).unwrap();
    assert_eq!((comp.start(clips), comp.end(clips)), (0, BAR));
    let plays: Vec<_> = comp.stretches(clips).iter().map(|s| (s.from, s.to, s.take)).collect();
    assert_eq!(plays, [(0, BAR / 2, 2), (BAR / 2, BAR, 1)]);
    let clip = &clips[0];
    let audio = clip.audio.as_ref().unwrap();
    assert_eq!((audio.takes.len(), audio.active), (3, 2));
    // The engine plays the second take from its 480th frame at the loop's
    // top: the sound that arrived 480 frames after the bar began, which is
    // the sound played on the bar.
    let mut second = audio.clone();
    second.active = 1;
    let engine = second.engine().unwrap();
    assert_eq!(engine.source_start, LATENCY as i64);
    assert_eq!(engine.pcm.data[LATENCY as usize], counter(BAR_FRAMES + LATENCY));
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// Undo while recording throws the pass in progress away — its file goes
/// with it — and the loop's next pass records as if nothing had happened.
#[test]
fn a_discarded_pass_leaves_nothing_and_the_next_pass_records() {
    let mut rig = Rig::new("discard");
    rig.record();
    rig.run(BAR_FRAMES / 2);
    rig.tx.send(MixerCommand::DiscardRecording).unwrap();
    rig.mixer.apply_pending();
    rig.run(BAR_FRAMES / 2 + BAR_FRAMES / 4);
    rig.stop();

    assert_eq!(rig.landed.len(), 1, "the thrown-away pass landed");
    assert_carries(&rig.landed[0], BAR_FRAMES, BAR_FRAMES / 4 + LATENCY);
    let files: Vec<_> = std::fs::read_dir(&rig.folder).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files.len(), 1, "the thrown-away pass left a file: {files:?}");
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// Not looping, a take runs from where recording started to where it
/// stopped, placed on the tick it started on.
#[test]
fn a_take_without_a_loop_starts_where_recording_did() {
    let mut rig = Rig::new("straight");
    rig.transport.toggle_loop();
    rig.transport.set_position(BAR);
    rig.record();
    rig.run(10_000);
    rig.stop();
    assert_eq!(rig.landed.len(), 1);
    assert_eq!(rig.landed[0].start_tick, BAR);
    assert_carries(&rig.landed[0], 0, 10_000 + LATENCY);
    assert!(rig.failed.is_empty() && rig.lost_frames == 0);
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// A disk too slow for the ring: the frames with no room are lost, but
/// counted — the take has silence where they were and everything after
/// them lands where it was played, not early by the stretch lost. And the
/// writer says how much went.
#[test]
fn a_disk_that_falls_behind_loses_a_stretch_not_the_timing() {
    let mut rig = Rig::new("stall");
    rig.transport.toggle_loop();
    rig.record();
    // Five seconds with the writer stalled: four fit in the ring, one does
    // not.
    rig.reading = false;
    rig.run(u64::from(RATE) * 5);
    rig.reading = true;
    rig.service();
    rig.run(u64::from(RATE));
    rig.stop();

    let ring = u64::from(RATE) * 4;
    assert_eq!(rig.lost_frames, u64::from(RATE), "the writer did not say how much was lost");
    assert_eq!(rig.landed.len(), 1);
    let data = frames_of(&rig.landed[0]);
    assert_eq!(data.len() as u64, u64::from(RATE) * 6 + LATENCY, "the take lost its length with its sound");
    for (n, &s) in data.iter().enumerate() {
        let n = n as u64;
        let want = if (ring..ring + u64::from(RATE)).contains(&n) { 0.0 } else { counter(n) };
        assert!(s == want, "frame {n} of the take is {s}, wanted {want}");
    }
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// A punch over bar 3 of a five-bar recording, played from the top with
/// the loop off: the take is caught from a bar before the punch-in to a
/// bar after the out, lands stacked on the clip, and plays bar 3 only —
/// the sound played on bar 3's downbeat, heard on it — the old take either
/// side of it, crossfaded.
#[test]
fn a_punched_take_plays_its_bar_and_keeps_a_bar_of_sound_either_side() {
    let mut rig = Rig::new("punch");
    rig.transport.toggle_loop();
    rig.transport.set_loop_range(BAR * 2, BAR * 3);
    rig.transport.set_punch(true);
    rig.record();
    rig.run(BAR_FRAMES * 5);
    rig.stop();
    assert_eq!(rig.landed.len(), 1, "the punch made more than one take");
    let landed = rig.landed[0].clone();
    // Caught from the first block at or past bar 2.
    assert!(landed.start_tick >= BAR && landed.start_tick < BAR + Transport::PPQ / 8, "caught from {}", landed.start_tick);
    let frames = landed.take.pcm.as_ref().unwrap().frames();
    assert!(frames > BAR_FRAMES * 3 - 1_000 && frames < BAR_FRAMES * 3 + 2_000, "{frames} frames is not three bars");

    // On a track with five bars of an older take, the punch on bar 3.
    let mut track = TrackState::new("vox", 0, true, TrackKind::Audio, Vec::new());
    track.mixer_id = Some(3);
    let mut nav = NavState::new(vec![track]);
    let mut old = landed.clone();
    old.start_tick = 0;
    old.take.pcm = Some(Arc::new(phosphor_plugin::sample::SamplePcm { data: vec![0.0; BAR_FRAMES as usize * 5], channels: 1, sample_rate: RATE as f32 }));
    old.take.skip = 0;
    nav.receive_audio_take(old);
    nav.loop_editor.set_region(BAR * 2, BAR * 3);
    nav.punch = phosphor_app::state::punch::Punch::On { pre_roll: 1 };
    nav.note_recording_starts();
    assert_eq!(nav.receive_audio_take(landed).map(|(_, p)| p), Some(Placed::Stacked(0)));
    let clips = &nav.tracks[0].clips;
    let comp = phosphor_app::state::comp::Comp::of(clips, 0, &nav.tempo).unwrap();
    let plays: Vec<_> = comp.stretches(clips).iter().map(|s| (s.from, s.to, s.take)).collect();
    assert_eq!(plays, [(0, BAR * 2, 0), (BAR * 2, BAR * 3, 1), (BAR * 3, BAR * 5, 0)]);
    // Bar 3's first tick hears the frame that came in a round trip after
    // the downbeat was played — to within a tick, which is where the take
    // was caught from.
    let engine = clips[1].audio.as_ref().unwrap().engine().unwrap();
    let heard = engine.pcm.data[engine.source_start as usize];
    let want = BAR_FRAMES * 2 + LATENCY;
    let near = (want - 30..want + 30).any(|n| counter(n) == heard);
    assert!(near, "bar 3 hears {heard}, not the stream near frame {want}");
    assert!(clips[1].audio.as_ref().unwrap().fades.crosses() && clips[2].audio.as_ref().unwrap().fades.crosses());
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// At 97 bpm on a 44.1 kHz device a bar is not a whole number of frames,
/// so a pass's take ends a fraction of a tick off the loop's end. Four and
/// a half passes land as one clip the loop long, each whole pass playing
/// the whole loop, the half pass its half and the pass before it the rest
/// — and never a tick of an older take left at a pass's end.
#[test]
fn loop_passes_at_an_odd_tempo_leave_no_sliver_of_an_older_take() {
    let mut rig = Rig::at("sliver", 97.0, 44_100);
    rig.record();
    let bar = 4.0 * 60.0 / 97.0 * 44_100.0;
    rig.run((bar * 4.5) as u64);
    rig.stop();
    assert_eq!(rig.landed.len(), 5);
    let mut track = TrackState::new("vox", 0, true, TrackKind::Audio, Vec::new());
    track.mixer_id = Some(3);
    let mut nav = NavState::new(vec![track]);
    nav.tempo = Arc::new(phosphor_core::tempo_map::TempoMap::constant(9_700));
    nav.loop_editor.set_region(0, BAR);
    for (pass, landed) in rig.landed.iter().enumerate() {
        nav.receive_audio_take(landed.clone());
        let clips = &nav.tracks[0].clips;
        let comp = phosphor_app::state::comp::Comp::of(clips, 0, &nav.tempo).unwrap();
        let plays: Vec<_> = comp.stretches(clips).iter().map(|s| (s.from, s.to, s.take)).collect();
        assert_eq!(comp.pieces().count(), clips.len(), "pass {pass}: a clip outside the comp: {plays:?}");
        assert!(plays.iter().all(|&(from, to, _)| to - from > Transport::PPQ), "pass {pass} left a sliver: {plays:?}");
        assert_eq!((plays[0].0, plays.last().unwrap().1), (0, BAR), "pass {pass} is not the loop long: {plays:?}");
        if pass < 4 {
            assert_eq!(plays, [(0, BAR, pass)], "pass {pass} does not play the whole loop");
        }
    }
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// A take that starts before the input's round trip is measured waits for
/// the measurement, rather than landing late by the whole round trip.
#[test]
fn a_take_started_before_the_measurement_takes_it_when_it_comes() {
    let mut rig = Rig::new("unmeasured");
    rig.transport.toggle_loop();
    rig.latency = None;
    rig.record();
    rig.run(5_000);
    rig.latency = Some(LATENCY);
    rig.run(5_000);
    rig.stop();
    assert_eq!(rig.landed.len(), 1);
    assert_eq!(rig.landed[0].take.skip, LATENCY as i64, "the take kept no delay");
    assert_carries(&rig.landed[0], 0, 10_000 + LATENCY);
    let _ = std::fs::remove_dir_all(&rig.folder);
}

/// A folder the disk will not write: said once, and the take lands all
/// the same — from memory, naming no file, for the next save to write.
#[test]
fn a_take_the_disk_refuses_lands_from_memory() {
    let mut rig = Rig::new("refused");
    std::fs::create_dir_all(rig.folder.parent().unwrap()).unwrap();
    std::fs::write(&rig.folder, b"a file where the folder should be").unwrap();
    rig.transport.toggle_loop();
    rig.record();
    rig.run(10_000);
    rig.stop();
    assert_eq!(rig.failed.len(), 1, "the refusal was not said exactly once: {:?}", rig.failed);
    assert_eq!(rig.landed.len(), 1, "the refused take was lost");
    assert!(rig.landed[0].take.path.as_os_str().is_empty(), "a take with no file named one");
    assert_carries(&rig.landed[0], 0, 10_000 + LATENCY);
    let _ = std::fs::remove_file(&rig.folder);
}
