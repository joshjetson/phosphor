//! Eight returns: every slot mixes, a removed return goes home whole and
//! closes the sends into it, and none of it reaches the allocator. Pre-fader
//! sends, resting returns, and the master's mono check.

use super::*;
use crate::fx::{Gain, MAX_FX_SLOTS};
use phosphor_dsp::synth::PhosphorSynth;

fn rig(max_frames: usize) -> (Sender<MixerCommand>, Mixer, Receiver<Retired>) {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, max_frames);
    let (retire_tx, retired) = crossbeam_channel::bounded(64);
    mixer.retire_into(retire_tx);
    (tx, mixer, retired)
}

fn apply(mixer: &mut Mixer) {
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
}

fn add_return(tx: &Sender<MixerCommand>, slot: ReturnSlot, gain: f32) {
    let handle = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(slot)));
    handle.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(slot), handle }).unwrap();
    tx.send(MixerCommand::AddFx { target: FxTarget::Return(slot), slot: 0, effect: Box::new(Gain::at(gain)) }).unwrap();
}

/// A track sending to slot 7 is heard through slot 7: the same note with
/// the send open is louder by exactly what the return gave back, so the
/// eighth return mixes like the first.
#[test]
fn the_eighth_slot_returns_into_the_master() {
    let render = |send: f32| {
        let (tx, mut mixer, _retired) = rig(64);
        let last = ReturnSlot::at(MAX_RETURNS - 1);
        add_return(&tx, last, 0.0);
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
        tx.send(MixerCommand::SetSendLevel { track_id: 0, send: last, gain: send }).unwrap();
        apply(&mut mixer);
        let transport = Transport::new(120.0);
        let mut out = vec![0.0f32; 128];
        let mut all = Vec::new();
        for block in 0..20 {
            let notes = if block == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
            mixer.process(&mut out, &notes, &transport);
            all.extend_from_slice(&out);
        }
        all
    };
    let (dry, sent) = (render(0.0), render(0.5));
    let energy = |v: &[f32]| v.iter().map(|s| s * s).sum::<f32>();
    assert!(energy(&dry) > 0.0, "the note did not sound");
    assert!(energy(&sent) > energy(&dry) * 1.2, "slot 7 never carried the send");
}

/// `RemoveReturn` sends the return's effects and its handle home down the
/// retire channel, closes every track's send into it, and leaves the slot
/// clean for the next return put in it.
#[test]
fn a_removed_return_goes_home_and_takes_its_sends() {
    let (tx, mut mixer, retired) = rig(64);
    let c = ReturnSlot::at(2);
    add_return(&tx, c, -3.0);
    tx.send(MixerCommand::AddFx { target: FxTarget::Return(c), slot: 1, effect: Box::new(Gain::at(-1.0)) }).unwrap();
    for id in 0..3 {
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::new(TrackHandle::new(id, TrackKind::Instrument)) })
            .unwrap();
        tx.send(MixerCommand::SetSendLevel { track_id: id, send: c, gain: 0.5 }).unwrap();
    }
    apply(&mut mixer);
    tx.send(MixerCommand::RemoveReturn { slot: c }).unwrap();
    apply(&mut mixer);
    let back: Vec<Retired> = retired.try_iter().collect();
    assert_eq!(back.iter().filter(|r| matches!(r, Retired::Effect(_))).count(), 2, "its two effects did not go home");
    assert_eq!(back.iter().filter(|r| matches!(r, Retired::Handle(_))).count(), 1, "its handle did not go home");
    assert!(mixer.tracks.iter().all(|t| t.send[c.index()] == 0.0), "a send into the removed return stayed open");
    let bus = &mixer.returns[c.index()];
    assert!(bus.chain.is_empty() && bus.handle.is_none() && !bus.dirty && bus.pdc.is_none());
}

/// The energy of `blocks` blocks of a synth note on track 0 — fader at
/// `volume`, muted or not — sent at unity to return 0, which takes its
/// sends before the faders or after.
fn sent_energy(volume: f32, muted: bool, pre_fader: bool) -> f32 {
    let (tx, mut mixer, _retired) = rig(64);
    let a = ReturnSlot::at(0);
    add_return(&tx, a, 0.0);
    tx.send(MixerCommand::SetReturn { slot: a, pan: 0.0, pre_fader }).unwrap();
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.set_volume(volume);
    handle.config.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
    tx.send(MixerCommand::SetSendLevel { track_id: 0, send: a, gain: 1.0 }).unwrap();
    apply(&mut mixer);
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; 128];
    let mut energy = 0.0;
    for block in 0..20 {
        let notes = if block == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
        mixer.process(&mut out, &notes, &transport);
        energy += out.iter().map(|s| s * s).sum::<f32>();
    }
    energy
}

/// A send taken before the fader plays with the fader at the bottom; one
/// taken after does not; and a muted track is silent in its reverb either
/// way, as Ableton has it.
#[test]
fn a_pre_fader_send_ignores_the_fader_and_obeys_mute() {
    assert!(sent_energy(0.0, false, true) > 0.0, "a pre-fader send went quiet with the fader");
    assert_eq!(sent_energy(0.0, false, false), 0.0, "a post-fader send played with the fader at the bottom");
    assert_eq!(sent_energy(1.0, true, true), 0.0, "a muted track was heard through its pre-fader send");
    assert_eq!(sent_energy(1.0, true, false), 0.0);
    // At unity the two taps are the same signal for a track at the centre.
    assert_eq!(sent_energy(1.0, false, true), sent_energy(1.0, false, false));
}

/// A return nothing sends to rests once its output has been silent for the
/// hold, and the first send wakes it; resting changes nothing heard — the
/// same song with the unused reverb, resting, and without it, is the same
/// samples.
#[test]
fn an_unused_return_rests_and_a_send_wakes_it() {
    let render = |with_reverb: bool| {
        let (tx, mut mixer, _retired) = rig(256);
        let b = ReturnSlot::at(1);
        let handle = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(b)));
        handle.config.set_volume(1.0);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(b), handle }).unwrap();
        if with_reverb {
            tx.send(MixerCommand::AddFx { target: FxTarget::Return(b), slot: 0, effect: Box::new(Gain::at(-3.0)) }).unwrap();
        }
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
        apply(&mut mixer);
        let transport = Transport::new(120.0);
        let mut out = vec![0.0f32; 512];
        let mut all = Vec::new();
        // Eight seconds of a held note, nothing sent to B.
        for block in 0..(8 * 48_000 / 256) {
            let notes = if block == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
            mixer.process(&mut out, &notes, &transport);
            all.extend_from_slice(&out);
        }
        let asleep = mixer.returns[b.index()].asleep;
        tx.send(MixerCommand::SetSendLevel { track_id: 0, send: b, gain: 0.5 }).unwrap();
        mixer.process(&mut out, &[], &transport);
        (all, asleep, mixer.returns[b.index()].asleep)
    };
    let (with, rested, after_send) = render(true);
    let (without, _, _) = render(false);
    assert!(rested, "an unused reverb kept running");
    assert!(!after_send, "a send did not wake it");
    assert_eq!(with, without, "resting changed what was heard");
}

/// The mono check sums the speakers' output — both sides the mean of the
/// two — while the master's meter still reads the stereo, and off is the
/// very same samples as never having had it.
#[test]
fn the_mono_check_sums_the_speakers_and_not_the_meter() {
    let render = |mono: Option<bool>| {
        let (tx, mut mixer, _retired) = rig(64);
        let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
        handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
        tx.send(MixerCommand::SetPan { track_id: 0, pan: -0.8 }).unwrap();
        if let Some(on) = mono {
            tx.send(MixerCommand::SetMonoCheck(on)).unwrap();
        }
        apply(&mut mixer);
        let transport = Transport::new(120.0);
        let mut out = vec![0.0f32; 128];
        let mut all = Vec::new();
        for block in 0..10 {
            let notes = if block == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
            mixer.process(&mut out, &notes, &transport);
            all.extend_from_slice(&out);
        }
        (all, mixer.master_vu.get())
    };
    let (stereo, stereo_vu) = render(None);
    let (mono, mono_vu) = render(Some(true));
    assert!(stereo.chunks(2).any(|f| f[0] != f[1]), "the panned note was not stereo");
    for (s, m) in stereo.chunks(2).zip(mono.chunks(2)) {
        assert_eq!(m[0], m[1]);
        assert_eq!(m[0], (s[0] + s[1]) * 0.5);
    }
    assert_eq!(stereo_vu, mono_vu, "the meter read the mono sum");
    assert_eq!(render(Some(false)).0, stereo, "off was not the same samples");
}

/// Eight returns, every one with a full chain and fed by every track, and
/// one of them removed mid-run: the callback never reaches the allocator.
#[test]
fn eight_full_returns_and_a_removal_do_not_allocate() {
    let max_frames = 256;
    let (tx, mut mixer, _retired) = rig(max_frames);
    for slot in ReturnSlot::all() {
        add_return(&tx, slot, -0.5);
        for fx in 1..MAX_FX_SLOTS {
            tx.send(MixerCommand::AddFx { target: FxTarget::Return(slot), slot: fx, effect: Box::new(Gain::at(-0.25)) }).unwrap();
        }
    }
    for id in 0..4 {
        let handle = Arc::new(TrackHandle::new(id, TrackKind::Instrument));
        handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
        tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
        tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
        tx.send(MixerCommand::SetSends { track_id: id, gains: [0.3; MAX_RETURNS] }).unwrap();
    }
    apply(&mut mixer);
    let transport = Arc::new(Transport::new(120.0));
    transport.play();
    let mut output = vec![0.0f32; max_frames * 2];
    mixer.process(&mut output, &[super::tests::make_note_on(60, 100)], &transport);
    let allocations = crate::alloc_count::allocations_during(|| {
        for block in 0..16 {
            if block == 5 {
                tx.send(MixerCommand::RemoveReturn { slot: ReturnSlot::at(4) }).unwrap();
            }
            mixer.process(&mut output, &[], &transport);
            transport.advance(max_frames as u32, 48_000);
        }
    });
    assert_eq!(allocations, 0, "eight returns and a removal reached the allocator");
}
