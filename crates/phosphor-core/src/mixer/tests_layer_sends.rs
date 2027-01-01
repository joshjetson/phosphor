//! A Dream layer's own sends, through the mixer: into the return they
//! name, under the track's fader, silenced by its mute — and a return
//! taking them before the fader keeps them with the fader down.

use super::*;
use crate::dream::{send, DreamHost, LayerSet, LayerSpec};
use crate::fx::Gain;
use phosphor_dsp::juno::Juno60Synth;

const FRAMES: usize = 128;

/// How loud the mix is over a held note on a Dream track whose one layer
/// sends `level` into return A — a return of unity gain — with the track
/// at `fader`, muted or not, and A before the fader or not.
fn energy(level: f32, fader: f32, muted: bool, pre: bool) -> f32 {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 48_000, FRAMES);
    let a = ReturnSlot::at(0);
    let ret = Arc::new(TrackHandle::new(usize::MAX, TrackKind::Return(a)));
    ret.config.set_volume(1.0);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Return(a), handle: ret }).unwrap();
    tx.send(MixerCommand::AddFx { target: FxTarget::Return(a), slot: 0, effect: Box::new(Gain::at(0.0)) }).unwrap();
    if pre {
        tx.send(MixerCommand::SetReturn { slot: a, pan: 0.0, pre_fader: true }).unwrap();
    }
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    handle.config.midi_active.store(true, std::sync::atomic::Ordering::Relaxed);
    handle.config.set_volume(fader);
    handle.config.muted.store(muted, std::sync::atomic::Ordering::Relaxed);
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    let patch = LayerSet::new(vec![LayerSpec { plugin: Some(Box::new(Juno60Synth::new())), ..LayerSpec::default() }]);
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(DreamHost::new(Some(Box::new(patch)))) }).unwrap();
    tx.send(MixerCommand::SetParameter { track_id: 0, param_index: send(0, 0), value: level }).unwrap();
    while !mixer.command_rx.is_empty() {
        mixer.drain_commands();
    }
    let transport = Transport::new(120.0);
    let mut out = vec![0.0f32; FRAMES * 2];
    let mut total = 0.0;
    for block in 0..40 {
        let notes = if block == 0 { vec![super::tests::make_note_on(60, 100)] } else { Vec::new() };
        mixer.process(&mut out, &notes, &transport);
        total += out.iter().map(|s| s * s).sum::<f32>();
    }
    total
}

#[test]
fn a_layer_send_is_heard_through_its_return() {
    let dry = energy(0.0, 1.0, false, false);
    let sent = energy(0.7, 1.0, false, false);
    assert!(dry > 0.0, "the note did not sound");
    assert!(sent > dry * 1.5, "the layer's send never reached the return: {sent} against {dry}");
}

/// The track's fader takes the layer's reverb with it; its mute silences
/// it; a return before the fader keeps it with the fader all the way down.
#[test]
fn the_fader_and_the_mute_reach_a_layer_send() {
    assert_eq!(energy(0.7, 0.0, false, false), 0.0, "a layer's post-fader send outlived the fader");
    assert_eq!(energy(0.7, 1.0, true, false), 0.0, "a muted track's layer still sent");
    assert_eq!(energy(0.7, 1.0, true, true), 0.0, "a muted track's layer still sent before the fader");
    assert!(energy(0.7, 0.0, false, true) > 0.0, "a send before the fader went with the fader");
}
