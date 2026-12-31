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
use phosphor_core::mixer::{MidiRoute, MixerCommand};

use super::snapshot::DreamTrack;
use super::{can_layer, Patch, Source};
use crate::midi_out::External;
use crate::state::InstrumentType;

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

/// `patch`'s layers, made: what the host plays.
#[must_use]
pub fn patch(patch: &Patch, routes: Routes) -> Box<dyn phosphor_plugin::Plugin + Send> {
    let specs = patch.layers.iter().map(|layer| match &layer.source {
        Source::External(ext) => LayerSpec { plugin: None, panel: Vec::new(), route: routes(ext) },
        Source::Sound(sound) => {
            let Some(instrument) = layer.instrument().filter(|&i| can_layer(i)) else {
                // A sound this build cannot make keeps its place, silent,
                // so the layers after it keep their numbers.
                return LayerSpec { plugin: None, panel: Vec::new(), route: None };
            };
            let panel = sound.panel(instrument);
            let mut plugin = crate::instrument::build_plugin(instrument);
            if instrument == InstrumentType::Wavetable {
                crate::wavetable::equip(plugin.as_mut(), &panel);
            }
            LayerSpec { plugin: Some(plugin), panel, route: None }
        }
    });
    Box::new(LayerSet::new(specs.collect()))
}

/// The command that gives track `track_id`'s host the patch `dream` plays
/// (or none), ready to be started on the sending side.
#[must_use]
pub fn command(track_id: usize, dream: &DreamTrack, routes: Routes) -> MixerCommand {
    MixerCommand::SetSamplerChild { track_id, child: dream.patch.as_ref().map(|p| patch(p, routes)) }
}
