//! A Dream patch, built for the engine.
//!
//! Off the audio thread, as every instrument is: each layer's instrument
//! made from its kind, a wavetable handed its tables, the panel carried
//! along to go on once the patch is started (`TrackShape::built`). The
//! patch reaches the track's host by the child-instrument road, so a
//! patch chosen while keys are held lets them ring on (see
//! `phosphor_core::dream`).
//!
//! A track's host itself is built empty, like any instrument, and handed
//! its patch straight after: one road for the first patch and every one
//! after, live or in a render.

use phosphor_core::dream::{LayerSet, LayerSpec};
use phosphor_core::fx::Effect;
use phosphor_core::mixer::{MidiRoute, MixerCommand};

use super::snapshot::DreamTrack;
use super::{can_layer, Patch, Source};
use crate::midi_out::External;
use crate::state::{FxInstance, InstrumentType, Meters};

/// Where a hardware layer's notes go now: its port's slot on the sender,
/// when the port is open. A render has no ports, and answers `None`.
pub type RouteOf<'a> = dyn Fn(&External) -> Option<MidiRoute> + 'a;

/// A borrowed [`RouteOf`].
pub type Routes<'a> = &'a RouteOf<'a>;

/// No ports: a render, a test, a song still loading.
#[must_use]
pub fn no_routes(_: &External) -> Option<MidiRoute> {
    None
}

/// `patch`'s layers, made: what the host plays, and each layer's effects'
/// meters in slot order, for the panels that draw them.
#[must_use]
pub fn patch(patch: &Patch, routes: Routes) -> (Box<dyn phosphor_plugin::Plugin + Send>, Vec<Vec<Meters>>) {
    let mut meters = Vec::with_capacity(patch.layers.len());
    let specs = patch.layers.iter().map(|layer| {
        let (effects, watched) = effects(&layer.fx);
        meters.push(watched);
        let spec = match &layer.source {
            Source::External(ext) => LayerSpec { route: routes(ext), ..LayerSpec::default() },
            Source::Sound(sound) => match layer.instrument().filter(|&i| can_layer(i)) {
                Some(instrument) => {
                    let panel = sound.panel(instrument);
                    let mut plugin = crate::instrument::build_plugin(instrument);
                    if instrument == InstrumentType::Wavetable {
                        crate::wavetable::equip(plugin.as_mut(), &panel);
                    }
                    LayerSpec { plugin: Some(plugin), panel, ..LayerSpec::default() }
                }
                // A sound this build cannot make keeps its place, silent,
                // so the layers after it keep their numbers.
                None => LayerSpec::default(),
            },
        };
        LayerSpec { effects, ..spec }
    });
    let set = LayerSet::new(specs.collect());
    (Box::new(set), meters)
}

/// An effect for a layer's chain, not yet started, and its bypass.
type Waiting = (Box<dyn Effect>, bool);

/// A layer's effects, made from its slots with their settings, each with
/// its bypass, and their meters.
fn effects(slots: &[FxInstance]) -> (Vec<Waiting>, Vec<Meters>) {
    slots
        .iter()
        .map(|slot| {
            let (effect, meters) = crate::engine_build::slot_effect(slot);
            ((effect, slot.bypass), meters)
        })
        .unzip()
}

/// The command that gives track `track_id`'s host the patch `dream` plays
/// (or none), ready to be started on the sending side, and the meters of
/// its layers' effects.
#[must_use]
pub fn command(track_id: usize, dream: &DreamTrack, routes: Routes) -> (MixerCommand, Vec<Vec<Meters>>) {
    let (child, meters) = match dream.patch.as_ref().map(|p| patch(p, routes)) {
        Some((child, meters)) => (Some(child), meters),
        None => (None, Vec::new()),
    };
    (MixerCommand::SetSamplerChild { track_id, child }, meters)
}

/// The meters just built, watched by the song's copy of the patch: its
/// compressors' gain reduction drawn from the compressors that play.
pub fn watch(dream: &mut DreamTrack, meters: Vec<Vec<Meters>>) {
    let Some(patch) = dream.patch.as_mut() else { return };
    for (layer, watched) in patch.layers.iter_mut().zip(meters) {
        for (slot, m) in layer.fx.iter_mut().zip(watched) {
            slot.watch(m);
        }
    }
}
