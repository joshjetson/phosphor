//! What the mix is done with goes back to the front end to be dropped, not
//! freed on the audio thread — see [`Retired`].

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use super::*;
use crate::fx::Gain;

/// An instrument that counts its own drops, and its releases in the
/// hundreds.
struct Probe(Arc<AtomicUsize>);

impl Drop for Probe {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Plugin for Probe {
    fn info(&self) -> phosphor_plugin::PluginInfo {
        phosphor_plugin::PluginInfo {
            name: "probe".into(),
            version: String::new(),
            author: String::new(),
            category: phosphor_plugin::PluginCategory::Instrument,
        }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], _: &mut [&mut [f32]], _: &[MidiEvent]) {}
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<phosphor_plugin::ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
    fn release(&mut self) {
        self.0.fetch_add(100, Ordering::SeqCst);
    }
}

#[test]
fn replaced_and_removed_things_come_back_rather_than_being_dropped_in_the_mix() {
    let (tx, rx) = mixer_command_channel();
    let (clip_tx, _clip_rx) = clip_snapshot_channel();
    let mut mixer = Mixer::new(rx, Arc::new(VuLevels::new()), clip_tx, 44_100, 256);
    let (retire_tx, retired) = crossbeam_channel::bounded(8);
    mixer.retire_into(retire_tx);

    let drops = Arc::new(AtomicUsize::new(0));
    let handle = Arc::new(TrackHandle::new(0, TrackKind::Instrument));
    tx.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(Probe(drops.clone())) }).unwrap();
    tx.send(MixerCommand::SetInstrument { track_id: 0, instrument: Box::new(Probe(drops.clone())) }).unwrap();
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 0, effect: Box::new(Gain::new()) }).unwrap();
    tx.send(MixerCommand::AddFx { target: FxTarget::Track(0), slot: 1, effect: Box::new(Gain::new()) }).unwrap();
    tx.send(MixerCommand::RemoveFx { target: FxTarget::Track(0), slot: 0 }).unwrap();
    tx.send(MixerCommand::RemoveTrack { track_id: 0 }).unwrap();
    mixer.apply_pending();

    assert_eq!(drops.load(Ordering::SeqCst), 200, "each was released in the mix, and none dropped there");
    let back: Vec<Retired> = retired.try_iter().collect();
    // The removed track comes back whole, its instrument and its effect in
    // it; the replaced instrument and the removed effect on their own.
    let held = |r: &Retired| match r {
        Retired::Track(track) => (usize::from(track.instrument.is_some()), track.chain.len()),
        _ => (0, 0),
    };
    let instruments = back.iter().filter(|r| matches!(r, Retired::Instrument(_))).count() + back.iter().map(|r| held(r).0).sum::<usize>();
    let effects = back.iter().filter(|r| matches!(r, Retired::Effect(_))).count() + back.iter().map(|r| held(r).1).sum::<usize>();
    assert_eq!((instruments, effects), (2, 2), "the replaced one, the removed track's, and both effects");
    drop(back);
    assert_eq!(drops.load(Ordering::SeqCst), 202, "dropped where they were received");
}
