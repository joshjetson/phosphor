//! A strip's channel processing in the engine: none is exactly the old
//! path, one installed shapes the track and its return, its controls turn
//! it, and putting it in, turning it and taking a return away never reach
//! the allocator or drop anything on the audio thread.

use super::*;
use crate::fx::Gain;
use phosphor_dsp::synth::PhosphorSynth;

fn rig() -> (Sender<MixerCommand>, Mixer, Receiver<Retired>) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 128);
    let (retire_tx, retired) = crossbeam_channel::bounded(64);
    mixer.retire_into(retire_tx);
    (tx, mixer, retired)
}

/// One synth track sending half its sound to return A, `setup` sent before
/// a note is played: the master's output for twenty blocks.
fn render(setup: impl Fn(&Sender<MixerCommand>)) -> Vec<f32> {
    let (tx, mut mixer, _retired) = rig();
    let a = ReturnSlot::at(0);
    let ret = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(a)));
    ret.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(a), handle: ret }).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
    tx.send(MixerCommand::SetSendLevel { track_id: 0, send: a, gain: 0.5 }).unwrap();
    setup(&tx);
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 256];
    let mut all = Vec::new();
    for block in 0..20 {
        let notes = if block == 0 { vec![super::tests::make_note_on(48, 100)] } else { Vec::new() };
        mixer.process(&mut out, &notes, &transport);
        all.extend_from_slice(&out);
    }
    all
}

fn channel(tx: &Sender<MixerCommand>, target: FxTarget, db: f32) {
    tx.send(MixerCommand::AddChannel { target, effect: Box::new(Gain::at(db)) }).unwrap();
}

fn energy(v: &[f32]) -> f32 {
    v.iter().map(|s| s * s).sum()
}

/// A strip with no channel is the old path; the master is told one and
/// takes none — it goes home.
#[test]
fn no_channel_is_the_old_path_and_the_master_takes_none() {
    let never = render(|_| {});
    assert!(energy(&never) > 0.0, "the note did not sound");
    let master = render(|tx| channel(tx, FxTarget::Master, -12.0));
    let bits = |v: &[f32]| v.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&master), bits(&never), "a channel on the master changed the mix");
}

/// A channel on the track is heard before its sends — the return hears it
/// too — one on the return shapes what it gives back, and its control
/// turns it.
#[test]
fn a_channel_shapes_the_track_and_the_return() {
    let never = render(|_| {});
    let track = render(|tx| channel(tx, FxTarget::Track(0), -12.0));
    assert!(energy(&track) < energy(&never) * 0.2, "the track's channel took nothing off");
    let ret = render(|tx| channel(tx, FxTarget::Return(ReturnSlot::at(0)), 6.0));
    assert!(energy(&ret) > energy(&never) * 1.05, "the return's channel did nothing");
    let turned = render(|tx| {
        channel(tx, FxTarget::Track(0), -12.0);
        tx.send(MixerCommand::SetChannelParam { target: FxTarget::Track(0), param: 0, value: 0.0 }).unwrap();
    });
    let bits = |v: &[f32]| v.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&turned), bits(&never), "the channel's control did not turn it back to unity");
}

/// A second channel replaces the first, which goes home; a removed return
/// sends its channel home; turning a channel never allocates.
#[test]
fn channels_go_home_and_turning_one_does_not_allocate() {
    let (tx, mut mixer, retired) = rig();
    let a = ReturnSlot::at(0);
    let ret = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(a)));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(a), handle: ret }).unwrap();
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::new(TrackHandle::new(0, TrackKind::Instrument)) }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
    channel(&tx, FxTarget::Track(0), -3.0);
    channel(&tx, FxTarget::Track(0), -6.0);
    channel(&tx, FxTarget::Return(a), -6.0);
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
    let effects = |r: &Receiver<Retired>| r.try_iter().filter(|x| matches!(x, Retired::Effect(_))).count();
    assert_eq!(effects(&retired), 1, "the replaced channel did not go home");
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 256];
    mixer.process(&mut out, &[super::tests::make_note_on(60, 100)], &transport);
    let mut allocations = 0;
    for block in 0..20 {
        // Sent outside the count: the channel is the front end's, and grows
        // on its side.
        tx.send(MixerCommand::SetChannelParam { target: FxTarget::Track(0), param: 0, value: -(block as f32) }).unwrap();
        allocations += crate::alloc_count::allocations_during(|| mixer.process(&mut out, &[], &transport));
    }
    assert_eq!(allocations, 0, "turning a channel reached the allocator");
    tx.send(MixerCommand::RemoveReturn { slot: a }).unwrap();
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
    assert_eq!(effects(&retired), 1, "the removed return's channel did not go home");
}
