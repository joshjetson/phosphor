//! LFOs through the whole mixer: a control swings round the player's
//! setting and comes back to it exactly, an LFO follows its effect along
//! the chain, the strip's moving gains are ramped rather than stepped, the
//! same song moves the same way twice, and none of it reaches the
//! allocator.

use std::sync::Mutex;

use super::tests::{add_fixed_track, make_note_on, FixedOutput};
use super::*;
use crate::fx::Gain;
use crate::modulation::{Division, Lfo, LfoSpec, Shape, Taper, Target};

pub(super) const RATE: u32 = 48_000;
pub(super) const BLOCK: usize = 512;

/// What a [`Probe`] has been told: each control's setting, what it is
/// playing at now (the setting, or an LFO's swing), and how many times it
/// was told anything.
#[derive(Default)]
pub(super) struct Probed {
    pub(super) set: [f32; 8],
    pub(super) heard: [f32; 8],
    pub(super) writes: usize,
}

/// An instrument that keeps its setting apart from what an LFO does to it,
/// the way a hosted plugin does, so a test can see both.
#[derive(Clone, Default)]
pub(super) struct Probe(pub(super) Arc<Mutex<Probed>>);

impl Plugin for Probe {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "Probe".into(),
            version: "0".into(),
            author: "test".into(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _sample_rate: f64, _max_buffer_size: usize) {}
    fn process(&mut self, _inputs: &[&[f32]], _outputs: &mut [&mut [f32]], _midi: &[MidiEvent]) {}
    fn parameter_count(&self) -> usize {
        8
    }
    fn parameter_info(&self, _index: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, index: usize) -> f32 {
        self.0.lock().unwrap().set[index]
    }
    fn set_parameter(&mut self, index: usize, value: f32) {
        let mut probed = self.0.lock().unwrap();
        probed.set[index] = value;
        probed.heard[index] = value;
        probed.writes += 1;
    }
    fn modulate_parameter(&mut self, index: usize, value: f32) {
        let mut probed = self.0.lock().unwrap();
        probed.heard[index] = value;
        probed.writes += 1;
    }
    fn reset(&mut self) {}
}

/// An offline mixer with one track, the transport rolling from the top.
pub(super) fn rig(instrument: Box<dyn Plugin + Send>) -> (Mixer, Sender<MixerCommand>, Transport, Arc<TrackHandle>) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clips) = clip_snapshot_channel();
    let mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, BLOCK, 1);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: handle.clone() }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument }).unwrap();
    let transport = Transport::new(120.0);
    transport.play();
    (mixer, tx, transport, handle)
}

/// One block, and the transport moved past it.
pub(super) fn block(mixer: &mut Mixer, transport: &Transport, out: &mut [f32]) {
    mixer.apply_pending();
    mixer.process(out, &[], transport);
    transport.advance((out.len() / 2) as u32, RATE);
}

/// An LFO on `target` around `base`, on a 0–1 knob, shaped by `shape`.
fn spec(target: Target, base: f32, shape: impl FnOnce(&mut Lfo)) -> Option<LfoSpec> {
    let mut lfo = Lfo::new(target, 7);
    shape(&mut lfo);
    Some(LfoSpec { lfo, base, taper: Taper::Linear { min: 0.0, max: 1.0 } })
}

/// A square at half depth: the top half of its cycle is the knob plus
/// half the travel, and the song's first blocks are in the top half.
fn square(lfo: &mut Lfo) {
    lfo.shape = Shape::Square;
    lfo.depth = 50;
}

#[test]
fn a_control_swings_round_the_knob_and_comes_back_to_it_exactly() {
    let probe = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(probe.clone()));
    let mut out = vec![0.0f32; BLOCK * 2];
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: 3, value: 0.4 }).unwrap();
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: spec(Target::Instrument(3), 0.4, square) }).unwrap();
    block(&mut mixer, &transport, &mut out);
    {
        let probed = probe.0.lock().unwrap();
        assert!((probed.heard[3] - 0.9).abs() < 1e-6, "swung: {}", probed.heard[3]);
        assert_eq!(probed.set[3], 0.4, "the setting is the player's");
    }

    // Turned while the LFO is on it: the swing follows the new setting.
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: 3, value: 0.2 }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert!((probe.0.lock().unwrap().heard[3] - 0.7).abs() < 1e-6);

    // Taken away: back on the knob, to the bit.
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: None }).unwrap();
    block(&mut mixer, &transport, &mut out);
    let probed = probe.0.lock().unwrap();
    assert_eq!(probed.heard[3].to_bits(), 0.2f32.to_bits());
    assert_eq!(probed.set[3].to_bits(), 0.2f32.to_bits());
}

#[test]
fn a_muted_lfo_leaves_its_control_on_the_knob() {
    let probe = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(probe.clone()));
    let mut out = vec![0.0f32; BLOCK * 2];
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 2, spec: spec(Target::Instrument(1), 0.6, square) }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert!((probe.0.lock().unwrap().heard[1] - 1.0).abs() < 1e-6);

    let muted = spec(Target::Instrument(1), 0.6, |lfo| {
        square(lfo);
        lfo.muted = true;
    });
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 2, spec: muted }).unwrap();
    block(&mut mixer, &transport, &mut out);
    let writes = probe.0.lock().unwrap().writes;
    assert_eq!(probe.0.lock().unwrap().heard[1], 0.6);
    for _ in 0..4 {
        block(&mut mixer, &transport, &mut out);
    }
    assert_eq!(probe.0.lock().unwrap().writes, writes, "a muted LFO writes nothing more");
}

#[test]
fn an_lfo_follows_its_effect_along_the_chain_and_goes_with_it() {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    let mut out = vec![0.0f32; BLOCK * 2];
    let target = FxTarget::Track(0);
    for slot in 0..2 {
        tx.send(MixerCommand::AddFx { target, slot, effect: Box::new(Gain::new()) }).unwrap();
    }
    let on = |slot| Target::Effect { slot, param: 0 };
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: spec(on(1), 0.0, square) }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert_eq!(mixer.tracks[0].lfo_target(0), Some(on(1)));

    tx.send(MixerCommand::MoveFx { target, from: 1, to: 0 }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert_eq!(mixer.tracks[0].lfo_target(0), Some(on(0)), "it moved with its effect");

    tx.send(MixerCommand::AddFx { target, slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert_eq!(mixer.tracks[0].lfo_target(0), Some(on(1)), "an effect in front pushed it along");

    tx.send(MixerCommand::RemoveFx { target, slot: 1 }).unwrap();
    block(&mut mixer, &transport, &mut out);
    assert_eq!(mixer.tracks[0].lfo_target(0), None, "its effect went, and so did it");
}

/// The left channel of a constant source under a pan LFO, `blocks` long.
fn panned(shape: Shape, division: &str, blocks: usize) -> Vec<f32> {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    let lfo = spec(Target::Pan, 0.0, |lfo| {
        lfo.shape = shape;
        lfo.depth = 100;
        lfo.division = Division::from_label(division).unwrap();
    })
    .map(|s| LfoSpec { taper: Taper::Linear { min: -1.0, max: 1.0 }, ..s });
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: lfo }).unwrap();
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut left = Vec::new();
    for _ in 0..blocks {
        block(&mut mixer, &transport, &mut out);
        left.extend(out.iter().step_by(2));
    }
    left
}

#[test]
fn a_moving_pan_is_ramped_not_stepped() {
    let left = panned(Shape::Sine, "1/16", 64);
    let widest = left.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    // An eighth of a second's cycle at full depth moves a block's worth of
    // pan by a quarter of the scale; a step would be that, in one sample.
    let at = left.windows(2).position(|w| (w[1] - w[0]).abs() == widest);
    assert!(widest < 0.005, "a step of {widest} in the pan at {at:?}: {:?}", at.map(|i| &left[i.saturating_sub(3)..i + 4]));
    let lowest = left.iter().copied().fold(1.0f32, f32::min);
    let highest = left.iter().copied().fold(0.0f32, f32::max);
    assert!(highest - lowest > 0.3, "the pan hardly moved: {lowest}..{highest}");
}

#[test]
fn sample_and_hold_steps_the_same_way_on_two_renders() {
    let first = panned(Shape::SampleHold, "1/8", 96);
    let second = panned(Shape::SampleHold, "1/8", 96);
    assert!(first.iter().zip(&second).all(|(a, b)| a.to_bits() == b.to_bits()), "two renders differ");
    let mut levels: Vec<u32> = first.iter().step_by(BLOCK).map(|s| s.to_bits()).collect();
    levels.dedup();
    assert!(levels.len() > 4, "sample and hold hardly stepped");
}

#[test]
fn stopped_an_lfo_runs_on_by_itself() {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    transport.stop();
    let lfo = spec(Target::Pan, 0.0, |lfo| {
        lfo.depth = 100;
        lfo.division = Division::from_label("1/4").unwrap();
    })
    .map(|s| LfoSpec { taper: Taper::Linear { min: -1.0, max: 1.0 }, ..s });
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: lfo }).unwrap();
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut lefts = Vec::new();
    for _ in 0..24 {
        block(&mut mixer, &transport, &mut out);
        lefts.push(out[0]);
    }
    assert_eq!(transport.position_ticks(), 0, "the song stayed where it was");
    let spread = lefts.iter().copied().fold(0.0f32, f32::max) - lefts.iter().copied().fold(1.0f32, f32::min);
    assert!(spread > 0.2, "the pan sat still: {spread}");
}

#[test]
fn a_track_moved_by_lfos_reaches_no_allocator() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, BLOCK);
    mixer.set_threads(4);
    let transport = Arc::new(Transport::new(120.0));
    let _handles: Vec<_> = (0..3).map(|id| super::tests::add_armed_synth(&tx, id)).collect();
    let _fixed = add_fixed_track(&tx, 3, 0.3);
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let every = [
        Target::Instrument(phosphor_dsp::synth::P_CUTOFF),
        Target::Effect { slot: 0, param: 0 },
        Target::Volume,
        Target::Pan,
        Target::Send(ReturnSlot::at(0)),
    ];
    for (slot, target) in every.into_iter().enumerate() {
        for track_id in [0, 3] {
            tx.send(MixerCommand::SetLfo { track_id, slot, spec: spec(target, 0.5, |lfo| lfo.shape = Shape::SampleHold) }).unwrap();
        }
    }
    mixer.drain_commands();
    transport.play();
    let mut output = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut output, &[make_note_on(60, 100)], &transport);

    // Commands queued now, drained inside: a mute and a removal write the
    // base back through the same doors.
    let muted = spec(Target::Pan, 0.5, |lfo| lfo.muted = true);
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 3, spec: muted }).unwrap();
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: None }).unwrap();
    tx.send(MixerCommand::SetParameter { track_id: 3, param_index: phosphor_dsp::synth::P_CUTOFF, value: 0.1 }).unwrap();
    let on_workers = mixer.workers.worker_allocations();
    let allocations = crate::alloc_count::allocations_during(|| {
        for _ in 0..16 {
            mixer.process(&mut output, &[], &transport);
            transport.advance(BLOCK as u32, RATE);
        }
        transport.pause();
        for _ in 0..4 {
            mixer.process(&mut output, &[], &transport);
        }
    });
    assert_eq!(allocations, 0, "the LFOs reached the allocator");
    assert_eq!(mixer.workers.worker_allocations() - on_workers, 0, "a worker reached the allocator");
}

/// A constant source through a gain effect, its pan, its fader and the
/// gain all under LFOs, played for a second and a half in blocks of
/// `frames`: both channels, interleaved.
fn strip_and_chain_under_lfos(frames: usize) -> Vec<f32> {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let lfo = |target, division: &str, taper| {
        spec(target, 0.0, |lfo| {
            lfo.depth = 80;
            lfo.division = Division::from_label(division).unwrap();
        })
        .map(|s| LfoSpec { taper, base: taper.value(0.5), ..s })
    };
    let pan = lfo(Target::Pan, "1/16", Taper::Linear { min: -1.0, max: 1.0 });
    let gain = lfo(Target::Effect { slot: 0, param: 0 }, "1/8t", Taper::Linear { min: -12.0, max: 12.0 });
    let fader = lfo(Target::Volume, "1/4.", Taper::Decibels { floor_db: -40.0, top_db: 6.0 });
    for (slot, spec) in [pan, gain, fader].into_iter().enumerate() {
        tx.send(MixerCommand::SetLfo { track_id: 0, slot, spec }).unwrap();
    }
    let mut out = vec![0.0f32; frames * 2];
    let mut all = Vec::new();
    while all.len() < RATE as usize * 3 {
        block(&mut mixer, &transport, &mut out);
        all.extend_from_slice(&out);
    }
    all
}

/// What you hear is what you get, for the strip and the inserts too: the
/// gains are ramped and the effects moved on the same step grid whatever
/// the block size, so an export in 512-frame blocks is playback in 64s.
#[test]
fn lfos_on_the_strip_and_an_effect_play_the_same_in_any_block_size() {
    let playback = strip_and_chain_under_lfos(64);
    let export = strip_and_chain_under_lfos(512);
    let worst = playback.iter().zip(&export).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "the export left playback by {worst}");
    let lowest = playback.iter().copied().fold(1.0f32, f32::min);
    let highest = playback.iter().copied().fold(0.0f32, f32::max);
    assert!(highest - lowest > 0.2, "nothing moved: {lowest}..{highest}");
}

/// Swapping the instrument lets the old instrument's LFOs go without
/// writing their setting into the new instrument — the control of that
/// number is somebody else's.
#[test]
fn swapping_the_instrument_writes_no_old_setting_into_the_new_one() {
    let old = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(old.clone()));
    let mut out = vec![0.0f32; BLOCK * 2];
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: spec(Target::Instrument(3), 0.4, square) }).unwrap();
    block(&mut mixer, &transport, &mut out);
    let new = Probe::default();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(new.clone()) }).unwrap();
    for _ in 0..3 {
        block(&mut mixer, &transport, &mut out);
    }
    assert_eq!(new.0.lock().unwrap().writes, 0, "the swap wrote into the new instrument");
}

/// Play pressed while a fader LFO free-runs: the strip ramps from where the
/// fader was rather than jumping to the song's place in the cycle.
#[test]
fn starting_the_song_under_a_fader_lfo_does_not_click() {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    transport.stop();
    let fader = spec(Target::Volume, 1.0, |lfo| {
        lfo.depth = 100;
        lfo.phase = 90;
        lfo.division = Division::from_label("1/4").unwrap();
    })
    .map(|s| LfoSpec { taper: Taper::Decibels { floor_db: -40.0, top_db: 6.0 }, ..s });
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: fader }).unwrap();
    let mut out = vec![0.0f32; BLOCK * 2];
    // Stopped long enough to be somewhere else in the cycle than bar 1.
    for _ in 0..21 {
        block(&mut mixer, &transport, &mut out);
    }
    let before = out[BLOCK * 2 - 2];
    transport.play();
    block(&mut mixer, &transport, &mut out);
    let step = (out[0] - before).abs();
    assert!(step < 0.02, "play jumped the fader: {before} then {}", out[0]);
}

/// Phosphor Synth holding a low C for two seconds at 180, its cutoff under
/// a 1/32 LFO `depth` deep, played in blocks of `block`.
fn synth_under_lfo(block: usize, depth: i8) -> Vec<f32> {
    use phosphor_dsp::synth::{PhosphorSynth, P_CUTOFF};
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clips) = clip_snapshot_channel();
    let mut mixer = Mixer::offline(rx, Arc::new(VuLevels::new()), clip_tx, RATE, 512, 1);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: P_CUTOFF, value: 0.5 }).unwrap();
    let lfo = spec(Target::Instrument(P_CUTOFF), 0.5, |lfo| {
        lfo.division = Division::from_label("1/32").unwrap();
        lfo.depth = depth;
    });
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: lfo }).unwrap();
    mixer.apply_pending();
    let transport = Transport::new(180.0);
    transport.play();
    let mut out = vec![0.0f32; block * 2];
    let mut all = Vec::new();
    let mut notes = vec![make_note_on(48, 110)];
    while all.len() < RATE as usize * 2 * 2 {
        mixer.process(&mut out, &notes, &transport);
        notes.clear();
        transport.advance(block as u32, RATE);
        all.extend_from_slice(&out);
    }
    all
}

/// What you hear is what you get: an export, played in big blocks, moves
/// an instrument's control exactly as playback does in small ones.
#[test]
fn an_lfo_on_an_instrument_plays_the_same_in_any_block_size() {
    let playback = synth_under_lfo(64, 25);
    let export = synth_under_lfo(512, 25);
    assert!(playback.iter().zip(&export).all(|(a, b)| a.to_bits() == b.to_bits()), "the export left playback");
    let still = synth_under_lfo(64, 0);
    assert!(playback.iter().zip(&still).any(|(a, b)| (a - b).abs() > 1e-3), "the LFO did nothing");
}

/// The question the stepping answers, measured: at the fastest synced rate
/// at 180 — a 1/32 cycle is 42 ms — how far is a cutoff moved in blocks of
/// one size from the same sweep moved in another?
///
/// Run with `--ignored --nocapture`; prints each difference relative to the
/// sound. Moved once a block, 512 frames came out 1.2 dB under the sound —
/// as loud as it — and 64 frames 18 dB under; moved every `LFO_STEP`
/// frames, 16 against 512 is 28 dB under and 64 against 512 is nothing.
#[test]
#[ignore = "a measurement, not a check"]
fn how_much_a_fast_lfo_steps_on_a_big_block() {
    let rms = |s: &[f32]| (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    let skip = RATE as usize / 4 * 2;
    for (depth, (a, b)) in [(0, (16, 512)), (25, (16, 64)), (25, (16, 512)), (25, (64, 512))] {
        let fine = synth_under_lfo(a, depth);
        let coarse = synth_under_lfo(b, depth);
        let n = fine.len().min(coarse.len());
        let diff: Vec<f32> = fine[skip..n].iter().zip(&coarse[skip..n]).map(|(a, b)| a - b).collect();
        let db = 20.0 * (rms(&diff) / rms(&fine[skip..n])).log10();
        println!("depth {depth}, blocks of {a} against {b}: the difference is {db:.1} dB under the sound");
    }
}
