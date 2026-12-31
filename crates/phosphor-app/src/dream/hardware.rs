//! A Dream patch's hardware layers, kept in step with the ports.
//!
//! A hardware layer names its port; the engine needs the port's slot on
//! the sender, which exists only while the port is open. The front end
//! asks, each frame, which Dream tracks' layers now land somewhere other
//! than where their patch was built to send — a synth plugged in, pulled
//! out, a port picked — and builds those patches again. A walk of the
//! tracks a frame, and for a Dream track with hardware layers, one route
//! looked up a layer.

use std::collections::HashMap;

use phosphor_core::mixer::MidiRoute;

use super::{Patch, Source};
use crate::midi_out::External;
use crate::state::TrackState;

/// Every port a Dream track's hardware layer names.
pub fn ports(tracks: &[TrackState]) -> impl Iterator<Item = &str> {
    tracks
        .iter()
        .filter_map(TrackState::dream_track)
        .filter_map(|d| d.patch.as_ref())
        .flat_map(|p| externals(p).map(|e| e.port.as_str()))
        .filter(|port| !port.is_empty())
}

/// A patch's hardware layers' settings, in layer order.
pub fn externals(patch: &Patch) -> impl Iterator<Item = &External> {
    patch.layers.iter().filter_map(|l| match &l.source {
        Source::External(ext) => Some(ext),
        Source::Sound(_) => None,
    })
}

/// The bank and program messages each hardware layer's synth is sent when
/// its patch is chosen, by port: none for a layer with no program set.
#[must_use]
pub fn programs(patch: &Patch) -> Vec<(String, Vec<[u8; 3]>)> {
    externals(patch)
        .filter(|e| !e.port.is_empty())
        .map(|e| (e.port.clone(), e.program_messages()))
        .filter(|(_, messages)| !messages.is_empty())
        .collect()
}

/// Where each Dream track's hardware layers were last built to send.
#[derive(Debug, Default)]
pub struct Routes {
    last: HashMap<usize, Vec<Option<MidiRoute>>>,
}

/// Where `patch`'s hardware layers send now, in layer order.
#[must_use]
pub fn routes(patch: Option<&Patch>, route_of: &dyn Fn(&External) -> Option<MidiRoute>) -> Vec<Option<MidiRoute>> {
    patch.map(|p| externals(p).map(route_of).collect()).unwrap_or_default()
}

impl Routes {
    /// Track `mixer_id`'s patch was just built to send on `routes` (see
    /// [`routes`]).
    pub fn built(&mut self, mixer_id: usize, routes: Vec<Option<MidiRoute>>) {
        self.last.insert(mixer_id, routes);
    }

    /// The tracks (by place) whose hardware layers would now send
    /// somewhere else than their patch was built for.
    pub fn moved(&self, tracks: &[TrackState], route_of: &dyn Fn(&External) -> Option<MidiRoute>) -> Vec<usize> {
        let mut moved = Vec::new();
        for (idx, track) in tracks.iter().enumerate() {
            let (Some(id), Some(patch)) = (track.mixer_id, track.dream_track().and_then(|d| d.patch.as_ref())) else { continue };
            if !patch.has_hardware() {
                continue;
            }
            let now = externals(patch).map(route_of);
            if !self.last.get(&id).is_some_and(|was| was.iter().copied().eq(now)) {
                moved.push(idx);
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dream::Layer;

    fn hardware(port: &str, program: Option<u8>) -> Layer {
        Layer::new(Source::External(External { port: port.into(), channel: 2, program, ..External::default() }))
    }

    #[test]
    fn programs_go_to_layers_that_have_one() {
        let mut patch = Patch::new("rig");
        patch.layers = vec![hardware("Juno", Some(4)), hardware("Prophet", None), crate::dream::tests::factory_layer(crate::state::InstrumentType::Rhodes, 0)];
        assert_eq!(programs(&patch), vec![("Juno".to_string(), vec![[0xC2, 4, 0]])]);
    }

    /// A port coming up moves the layer's route, and the patch is built
    /// again once; then nothing has moved.
    #[test]
    fn a_port_coming_up_rebuilds_the_patch_once() {
        let mut patch = Patch::new("rig");
        patch.layers = vec![hardware("Juno", None)];
        let mut track = TrackState::new("dream", 0, false, phosphor_core::project::TrackKind::Instrument, Vec::new());
        track.instrument_type = Some(crate::state::InstrumentType::Dream);
        track.mixer_id = Some(7);
        track.dream = Some(Box::new(crate::dream::snapshot::DreamTrack::on("b", patch.clone())));
        let tracks = vec![track];
        let closed = |_: &External| None;
        let open = |e: &External| Some(MidiRoute { port: 1, channel: e.channel, latency_us: 0 });
        let mut sent = Routes::default();
        sent.built(7, routes(Some(&patch), &closed));
        assert!(sent.moved(&tracks, &closed).is_empty());
        assert_eq!(sent.moved(&tracks, &open), vec![0]);
        sent.built(7, routes(Some(&patch), &open));
        assert!(sent.moved(&tracks, &open).is_empty());
    }
}
