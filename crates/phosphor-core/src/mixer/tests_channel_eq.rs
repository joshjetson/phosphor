//! The channel EQ in the engine: flat it is the very samples, turned it
//! shapes the track and its return, and turning it never reaches the
//! allocator.

use super::*;
use phosphor_dsp::fx::channel_eq::EqSettings;
use phosphor_dsp::synth::PhosphorSynth;

/// One synth track sending half its sound to return A, `setup` sent before
/// a note is played: the master's output for twenty blocks.
fn render(setup: impl Fn(&Sender<MixerCommand>)) -> Vec<f32> {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 128);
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

fn eq(tx: &Sender<MixerCommand>, target: FxTarget, eq: EqSettings) {
    tx.send(MixerCommand::SetChannelEq { target, eq }).unwrap();
}

/// **Flat is bit-identical.** A strip told a flat EQ, or one switched out
/// with its knobs turned, is the same samples as one never told anything.
#[test]
fn a_flat_or_switched_out_eq_changes_nothing() {
    let never = render(|_| {});
    assert!(never.iter().any(|s| s.abs() > 1e-3), "the note did not sound");
    let flat = render(|tx| eq(tx, FxTarget::Track(0), EqSettings::FLAT));
    let out = render(|tx| {
        eq(tx, FxTarget::Track(0), EqSettings { on: false, low_db: 12.0, low_cut: true, ..EqSettings::FLAT });
        eq(tx, FxTarget::Return(ReturnSlot::at(0)), EqSettings { on: false, high_db: -9.0, ..EqSettings::FLAT });
    });
    let bits = |v: &[f32]| v.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&flat), bits(&never), "a flat EQ changed the mix");
    assert_eq!(bits(&out), bits(&never), "an EQ switched out changed the mix");
    // The master is not a channel with an EQ: told one, nothing happens.
    let master = render(|tx| eq(tx, FxTarget::Master, EqSettings { low_db: 15.0, ..EqSettings::FLAT }));
    assert_eq!(bits(&master), bits(&never));
}

/// A turned EQ is heard: the low cut and a low cut of the shelf take the
/// low synth note's weight off the track, and the return's own EQ changes
/// what it gives back.
#[test]
fn a_turned_eq_shapes_the_track_and_the_return() {
    let energy = |v: &[f32]| v.iter().map(|s| s * s).sum::<f32>();
    let never = render(|_| {});
    let cut = render(|tx| eq(tx, FxTarget::Track(0), EqSettings { low_cut: true, low_db: -15.0, mid_db: -15.0, ..EqSettings::FLAT }));
    assert!(energy(&cut) < energy(&never) * 0.7, "the EQ took nothing off: {} against {}", energy(&cut), energy(&never));
    let ret = render(|tx| eq(tx, FxTarget::Return(ReturnSlot::at(0)), EqSettings { low_db: 15.0, mid_db: 12.0, ..EqSettings::FLAT }));
    assert!(energy(&ret) > energy(&never) * 1.1, "the return's EQ did nothing");
    assert!(cut.iter().chain(&ret).all(|s| s.is_finite()));
}

/// Knobs turned block after block, a switch thrown, the EQ waking and
/// falling asleep: the callback never reaches the allocator.
#[test]
fn turning_the_eq_does_not_allocate() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 128);
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 256];
    mixer.process(&mut out, &[super::tests::make_note_on(60, 100)], &transport);
    // Each command sent outside the count — the channel is the front
    // end's, and grows on its side — and each block counted.
    let mut allocations = 0;
    for block in 0..40 {
        let turned = EqSettings { high_db: (block % 7) as f32 - 3.0, low_cut: block % 10 < 5, ..EqSettings::FLAT };
        let settings = if block > 30 { EqSettings::FLAT } else { turned };
        tx.send(MixerCommand::SetChannelEq { target: FxTarget::Track(0), eq: settings }).unwrap();
        allocations += crate::alloc_count::allocations_during(|| mixer.process(&mut out, &[], &transport));
    }
    assert_eq!(allocations, 0, "turning the EQ reached the allocator");
}
