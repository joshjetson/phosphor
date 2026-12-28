//! Automation lanes through the whole mixer: a fader ramp is heard as
//! drawn, a lane on an instrument or an effect sets its control and lets it
//! go back to the player's setting, an LFO swings around a lane, a mute
//! lane ramps rather than clicks, every block size plays alike, and none of
//! it reaches the allocator.

use super::tests::{add_fixed_track, make_note_on, FixedOutput};
use super::tests_lfo::{block, rig, Probe, BLOCK, RATE};
use super::*;
use crate::envelope::{EngineLane, Envelopes, Param, Point};
use crate::fx::Gain;
use crate::modulation::{Lfo, LfoSpec, Shape, Taper, Target};

/// One bar of 4/4, in ticks.
const BAR: i64 = Transport::PPQ * 4;

fn lane(param: Param, taper: Taper, points: &[(i64, f32)]) -> EngineLane {
    let points: Vec<Point> = points.iter().map(|&(t, p)| Point::new(t, p)).collect();
    EngineLane { param, points: Arc::from(points), taper, base: taper.value(0.5) }
}

fn send(tx: &Sender<MixerCommand>, lanes: Vec<EngineLane>) {
    let envelopes = (!lanes.is_empty()).then(|| Arc::new(Envelopes { lanes }));
    tx.send(MixerCommand::SetEnvelopes { track_id: 0, envelopes }).unwrap();
}

const FADER: Taper = Taper::Decibels { floor_db: -40.0, top_db: 6.0 };
const UNIT: Taper = Taper::Linear { min: 0.0, max: 1.0 };

/// The loudest sample of each block of `frames`, `blocks` of them.
fn peaks(mixer: &mut Mixer, transport: &Transport, frames: usize, blocks: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; frames * 2];
    (0..blocks)
        .map(|_| {
            block(mixer, transport, &mut out);
            out.iter().fold(0.0f32, |a, s| a.max(s.abs()))
        })
        .collect()
}

#[test]
fn a_fader_ramp_is_heard_as_drawn() {
    // Quiet enough that the top of the fader stays under the master's
    // safety limiter.
    let source = 0.2;
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(source)));
    // From silence to the top of the fader over one bar, then held.
    send(&tx, vec![lane(Param::Control(Target::Volume), FADER, &[(0, 0.0), (BAR, 1.0)])]);
    let bar_frames = (RATE as usize) * 2; // a bar of 4/4 at 120
    let blocks = bar_frames / BLOCK + 8;
    let heard = peaks(&mut mixer, &transport, BLOCK, blocks);
    assert!(heard[0] < 0.01, "the ramp starts silent: {}", heard[0]);
    for pair in heard.windows(2).take(bar_frames / BLOCK - 1) {
        assert!(pair[1] >= pair[0] - 1e-6, "a ramp up never falls: {pair:?}");
    }
    let top = source * FADER.value(1.0) * crate::fx::pan_gains(0.0).0;
    let last = *heard.last().unwrap();
    assert!((last - top).abs() < 1e-3, "it holds at the top: {last} vs {top}");
    // Halfway along the bar the fader is halfway along its travel, in dB.
    let middle = heard[bar_frames / BLOCK / 2];
    let expected = source * FADER.value(0.5) * crate::fx::pan_gains(0.0).0;
    assert!((middle - expected).abs() < expected * 0.05, "halfway: {middle} vs {expected}");
}

#[test]
fn a_fader_left_at_the_bottom_is_heard_where_its_lane_has_it() {
    let (mut mixer, tx, transport, handle) = rig(Box::new(FixedOutput(0.5)));
    handle.config.set_volume(0.0);
    send(&tx, vec![lane(Param::Control(Target::Volume), FADER, &[(0, 0.8)])]);
    let heard = peaks(&mut mixer, &transport, BLOCK, 4);
    assert!(heard[3] > 0.1, "the lane is the fader: {heard:?}");
    // Its lane taken away, the player's fader is back: silent.
    send(&tx, Vec::new());
    let heard = peaks(&mut mixer, &transport, BLOCK, 4);
    assert!(heard[3] < 1e-6, "back on the player's fader: {heard:?}");
}

#[test]
fn a_lane_sets_an_instrument_control_and_lets_go_to_the_setting() {
    let probe = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(probe.clone()));
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: 2, value: 0.3 }).unwrap();
    let mut l = lane(Param::Control(Target::Instrument(2)), UNIT, &[(0, 0.0), (BAR, 1.0)]);
    l.base = 0.3;
    send(&tx, vec![l]);
    let mut out = vec![0.0f32; BLOCK * 2];
    let quarter = (RATE as usize / 2) / BLOCK; // blocks in a beat
    for _ in 0..quarter * 2 {
        block(&mut mixer, &transport, &mut out);
    }
    let at = probe.0.lock().unwrap().set[2];
    assert!((at - 0.5).abs() < 0.02, "halfway through the bar, halfway up: {at}");

    // Stopped, the control follows the playhead.
    transport.pause();
    transport.set_position(BAR / 4);
    block(&mut mixer, &transport, &mut out);
    let at = probe.0.lock().unwrap().set[2];
    assert!((at - 0.25).abs() < 1e-4, "stopped at beat 2: {at}");
    let writes = probe.0.lock().unwrap().writes;
    for _ in 0..4 {
        block(&mut mixer, &transport, &mut out);
    }
    assert_eq!(probe.0.lock().unwrap().writes, writes, "a still lane leaves its control alone");

    // The lane taken away: back on the player's setting, to the bit.
    send(&tx, Vec::new());
    block(&mut mixer, &transport, &mut out);
    assert_eq!(probe.0.lock().unwrap().set[2].to_bits(), 0.3f32.to_bits());
}

#[test]
fn an_lfo_swings_around_the_lane() {
    let probe = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(probe.clone()));
    send(&tx, vec![lane(Param::Control(Target::Instrument(4)), UNIT, &[(0, 0.2)])]);
    let mut lfo = Lfo::new(Target::Instrument(4), 3);
    lfo.shape = Shape::Square;
    lfo.depth = 50;
    tx.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: Some(LfoSpec { lfo, base: 0.9, taper: UNIT }) }).unwrap();
    let mut out = vec![0.0f32; BLOCK * 2];
    block(&mut mixer, &transport, &mut out);
    let probed = probe.0.lock().unwrap();
    assert!((probed.heard[4] - 0.7).abs() < 1e-6, "the lane's 0.2 plus half the travel: {}", probed.heard[4]);
    assert!((probed.set[4] - 0.2).abs() < 1e-6, "the setting is the lane's: {}", probed.set[4]);
}

#[test]
fn a_lane_follows_its_effect_along_the_chain() {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    let target = FxTarget::Track(0);
    tx.send(MixerCommand::AddFx { target, slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let gain = Taper::Linear { min: -24.0, max: 24.0 };
    send(&tx, vec![lane(Param::Control(Target::Effect { slot: 0, param: 0 }), gain, &[(0, 0.25)])]);
    let before = peaks(&mut mixer, &transport, BLOCK, 4)[3];
    // Another gain goes in ahead of it: the lane stays on its own effect.
    tx.send(MixerCommand::AddFx { target, slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let after = peaks(&mut mixer, &transport, BLOCK, 8)[7];
    assert!((before - after).abs() < 1e-4, "{before} then {after}");
    assert!(before < 0.2, "-12 dB is heard: {before}");
}

#[test]
fn a_mute_lane_ramps_and_silences() {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    let mut points = [Point::new(0, 0.0), Point::new(BAR / 4, 1.0)];
    points[0].hold = true;
    let mute = EngineLane { param: Param::Mute, points: Arc::from(points), taper: UNIT, base: 0.0 };
    send(&tx, vec![mute]);
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut all = Vec::new();
    for _ in 0..(RATE as usize) / BLOCK {
        block(&mut mixer, &transport, &mut out);
        all.extend(out.chunks(2).map(|f| f[0]));
    }
    assert!(all[100] > 0.1, "heard before the mute");
    assert!(all.last().unwrap().abs() < 1e-6, "silent after");
    let jump = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(jump < 0.05, "the mute ramps, it does not click: {jump}");
}

/// A constant source through a gain, its fader, pan, the gain and a send
/// under lanes, for three seconds in blocks of `frames`.
fn strip_and_chain_under_lanes(frames: usize) -> Vec<f32> {
    let (mut mixer, tx, transport, _handle) = rig(Box::new(FixedOutput(0.5)));
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let mut bent = [Point::new(0, 0.1), Point::new(BAR, 0.9), Point::new(BAR + BAR / 2, 0.3)];
    bent[0].bend = 0.6;
    send(
        &tx,
        vec![
            EngineLane { param: Param::Control(Target::Volume), points: Arc::from(bent), taper: FADER, base: 1.0 },
            lane(Param::Control(Target::Pan), Taper::Linear { min: -1.0, max: 1.0 }, &[(0, 0.0), (BAR / 3, 1.0), (BAR, 0.5)]),
            lane(Param::Control(Target::Effect { slot: 0, param: 0 }), Taper::Linear { min: -12.0, max: 12.0 }, &[(0, 1.0), (BAR * 2, 0.0)]),
        ],
    );
    let mut out = vec![0.0f32; frames * 2];
    let mut all = Vec::new();
    while all.len() < RATE as usize * 6 {
        block(&mut mixer, &transport, &mut out);
        all.extend_from_slice(&out);
    }
    all
}

/// What you hear is what you get: lanes read the song on the step grid
/// whatever the block size, so an export in 512-frame blocks is playback
/// in 64s.
#[test]
fn lanes_play_the_same_in_any_block_size() {
    let playback = strip_and_chain_under_lanes(64);
    let export = strip_and_chain_under_lanes(512);
    let worst = playback.iter().zip(&export).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-6, "the export left playback by {worst}");
    let lowest = playback.iter().copied().fold(1.0f32, f32::min);
    let highest = playback.iter().copied().fold(0.0f32, f32::max);
    assert!(highest - lowest > 0.2, "nothing moved: {lowest}..{highest}");
}

#[test]
fn swapping_the_instrument_writes_no_lane_into_the_new_one() {
    let old = Probe::default();
    let (mut mixer, tx, transport, _handle) = rig(Box::new(old.clone()));
    send(&tx, vec![lane(Param::Control(Target::Instrument(5)), UNIT, &[(0, 0.9)])]);
    let mut out = vec![0.0f32; BLOCK * 2];
    block(&mut mixer, &transport, &mut out);
    assert!((old.0.lock().unwrap().set[5] - 0.9).abs() < 1e-6);
    let new = Probe::default();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(new.clone()) }).unwrap();
    for _ in 0..3 {
        block(&mut mixer, &transport, &mut out);
    }
    // The front end's next list takes the lane away: nothing of the old
    // instrument's is put back on the new one.
    send(&tx, Vec::new());
    block(&mut mixer, &transport, &mut out);
    assert_eq!(new.0.lock().unwrap().writes, 0, "the lane reached the new instrument");
}

#[test]
fn a_track_under_lanes_reaches_no_allocator() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, RATE, BLOCK);
    mixer.set_threads(4);
    let transport = Arc::new(Transport::new(120.0));
    let _synth = super::tests::add_armed_synth(&tx, 0);
    let _fixed = add_fixed_track(&tx, 1, 0.3);
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    let many: Vec<(i64, f32)> = (0..400).map(|i| (i * 40, (i % 7) as f32 / 7.0)).collect();
    let lanes = vec![
        lane(Param::Control(Target::Instrument(phosphor_dsp::synth::P_CUTOFF)), UNIT, &many),
        lane(Param::Control(Target::Effect { slot: 0, param: 0 }), Taper::Linear { min: -12.0, max: 12.0 }, &many),
        lane(Param::Control(Target::Volume), FADER, &many),
        lane(Param::Control(Target::Pan), Taper::Linear { min: -1.0, max: 1.0 }, &many),
        lane(Param::Control(Target::Send(ReturnSlot::at(0))), FADER, &many),
        lane(Param::Mute, UNIT, &[(0, 0.0), (BAR, 1.0), (BAR * 2, 0.0)]),
    ];
    for track_id in [0, 1] {
        let envelopes = Some(Arc::new(Envelopes { lanes: lanes.clone() }));
        tx.send(MixerCommand::SetEnvelopes { track_id, envelopes }).unwrap();
    }
    mixer.drain_commands();
    transport.play();
    let mut output = vec![0.0f32; BLOCK * 2];
    mixer.process(&mut output, &[make_note_on(60, 100)], &transport);
    let on_workers = mixer.workers.worker_allocations();
    let allocations = crate::alloc_count::allocations_during(|| {
        for i in 0..48 {
            mixer.process(&mut output, &[], &transport);
            transport.advance(BLOCK as u32, RATE);
            if i == 30 {
                // The loop going round: a jump back, one search.
                transport.set_position(0);
            }
        }
        transport.pause();
        for _ in 0..4 {
            mixer.process(&mut output, &[], &transport);
        }
    });
    assert_eq!(allocations, 0, "the lanes reached the allocator");
    assert_eq!(mixer.workers.worker_allocations() - on_workers, 0, "a worker reached the allocator");
}
