//! The effect tap in the mix: it moves in and out, and from chain to
//! chain, without the audio thread allocating or freeing; it hears its one
//! slot from whichever core runs the strip; it changes nothing heard; and a
//! track taken away takes its tap home with it.

use super::tests_retire_clips::{frees_applying, rig, touched_applying};
use super::*;
use crate::fx::tap::fx_tap;
use crate::fx::Gain;
use crate::record_tap::TapKeep;
use phosphor_dsp::synth::PhosphorSynth;

/// A tap at `slot`, its rings kept in `keep` as the screen keeps them.
fn tap_at(slot: usize, keep: &mut Vec<TapKeep>) -> (crate::fx::tap::FxTap, crate::fx::tap::FxTapReader) {
    let (tap, reader, keeps) = fx_tap(slot, 48_000);
    keep.extend(keeps);
    (tap, reader)
}

fn gone(retired: &Receiver<Retired>) -> usize {
    retired.try_iter().filter(|r| matches!(r, Retired::FxTap(_))).count()
}

/// In, moved to the master, taken away, and sent to a track that is not
/// there: nothing allocated or freed where the commands are applied, and
/// every tap that leaves goes home.
#[test]
fn a_tap_moves_in_and_out_without_touching_the_allocator() {
    let (mut mixer, retired) = rig(0);
    mixer.apply_command(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::at(-6.0)) });
    let mut keep = Vec::new();
    let (first, _a) = tap_at(0, &mut keep);
    let (second, _b) = tap_at(0, &mut keep);
    let (stray, _c) = tap_at(0, &mut keep);
    let steps = vec![
        vec![MixerCommand::SetFxTap { target: FxTarget::Track(0), tap: Some(first) }],
        vec![MixerCommand::SetFxTap { target: FxTarget::Master, tap: Some(second) }],
        vec![MixerCommand::SetFxTap { target: FxTarget::Master, tap: None }],
        vec![MixerCommand::SetFxTap { target: FxTarget::Track(9), tap: Some(stray) }],
    ];
    for (step, commands) in steps.into_iter().enumerate() {
        assert_eq!(touched_applying(&mut mixer, commands), (0, 0), "step {step} touched the allocator");
    }
    assert_eq!(gone(&retired), 3, "the moved, the closed and the stray taps all go home");
    assert!(mixer.tracks[0].chain.tap().is_none() && mixer.master_chain.tap().is_none());
}

/// A track taken away takes its tap with it, freeing nothing there, and
/// the next tap finds no chain to take the old one out of.
#[test]
fn a_removed_track_takes_its_tap_home() {
    let (mut mixer, retired) = rig(0);
    mixer.apply_command(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::at(0.0)) });
    let mut keep = Vec::new();
    let (tap, _reader) = tap_at(0, &mut keep);
    mixer.apply_command(MixerCommand::SetFxTap { target: FxTarget::Track(0), tap: Some(tap) });
    assert_eq!(frees_applying(&mut mixer, vec![MixerCommand::RemoveTrack { track_id: 0 }]), 0);
    let track = retired.try_iter().find_map(|r| match r {
        Retired::Track(track) => Some(track),
        _ => None,
    });
    assert!(track.is_some_and(|t| t.chain.tap().is_some()), "the track went home without its tap");
    let (next, _r) = tap_at(0, &mut keep);
    assert_eq!(touched_applying(&mut mixer, vec![MixerCommand::SetFxTap { target: FxTarget::Master, tap: Some(next) }]), (0, 0));
}

/// Six synths, each through a −6 dB insert, the mix on every core: the
/// tap on the fourth hears that strip's insert either side — its input
/// twice its output once the gain has settled — and silence before the
/// note; the mix allocates nothing on any thread with the tap in; and what
/// is heard is the same samples as with no tap at all.
#[test]
fn the_tap_hears_its_slot_on_any_core_and_changes_nothing_heard() {
    let render = |tapped: bool| {
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, _clip_rx) = clip_snapshot_channel();
        let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, 128);
        let (retire_tx, _retired) = crossbeam_channel::bounded(64);
        mixer.retire_into(retire_tx);
        for id in 0..6 {
            let handle = Arc::new(TrackHandle::new(id, TrackKind::Instrument));
            handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
            tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
            tx.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(PhosphorSynth::new()) }).unwrap();
            tx.send(MixerCommand::AddFx { target: FxTarget::Track(id), slot: 0, effect: Box::new(Gain::at(-6.0)) }).unwrap();
        }
        let mut keep = Vec::new();
        let reader = tapped.then(|| {
            let (tap, reader) = tap_at(0, &mut keep);
            tx.send(MixerCommand::SetFxTap { target: FxTarget::Track(3), tap: Some(tap) }).unwrap();
            reader
        });
        while !mixer.command_rx.is_empty() {
            mixer.drain_commands();
        }
        let transport = Transport::new(120.0);
        let mut out = vec![0.0f32; 256];
        let mut all = Vec::new();
        // A block of silence, then the note.
        mixer.process(&mut out, &[], &transport);
        all.extend_from_slice(&out);
        let mut silent = None;
        if let Some(reader) = reader.as_ref() {
            assert_eq!(reader.pre.available(), 128, "a block of silence in");
            silent = Some(reader.pre.available());
        }
        mixer.process(&mut out, &[super::tests::make_note_on(57, 100)], &transport);
        all.extend_from_slice(&out);
        let on_workers = mixer.workers.worker_allocations();
        let mut here = 0;
        for _ in 0..40 {
            here += crate::alloc_count::allocations_during(|| mixer.process(&mut out, &[], &transport));
            all.extend_from_slice(&out);
        }
        assert_eq!(here, 0, "the mix allocated on the callback's thread");
        assert_eq!(mixer.workers.worker_allocations() - on_workers, 0, "a worker allocated");
        (all, reader, silent, keep)
    };
    let (plain, ..) = render(false);
    let (tapped, reader, silent, _keep) = render(true);
    let bits = |v: &[f32]| v.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&tapped), bits(&plain), "the tap changed what is heard");

    let mut reader = reader.unwrap();
    let frames = 42 * 128;
    assert_eq!(reader.pre.available(), frames);
    assert_eq!(reader.post.available(), frames);
    assert_eq!(silent, Some(128));
    let read = |ring: &mut crate::record_tap::TakeReader| {
        let mut all = vec![0.0; frames * 2];
        assert_eq!(ring.read(&mut all), frames);
        all
    };
    let (pre, post) = (read(&mut reader.pre), read(&mut reader.post));
    assert!(pre[..256].iter().all(|&s| s == 0.0), "the block before the note was not silence");
    let rms = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
    let tail = frames * 2 - 20 * 256;
    let (into, out) = (rms(&pre[tail..]), rms(&post[tail..]));
    assert!(into > 1e-3, "the note did not reach the tap");
    assert!((out / into - 0.5).abs() < 0.01, "out {out} over in {into}: not the insert's -6 dB");
}
