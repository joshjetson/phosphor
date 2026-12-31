//! An instrument's own hardware layers out to their synths.
//!
//! A Dream patch can have a hardware synth as one of its layers: the patch
//! lists what that layer would play, each event with its route (see
//! [`phosphor_plugin::routed`]), and this pass stamps and pushes them the
//! way an external-synth track's notes go — the same clock, the same
//! compensation, the synth's own latency. A track that goes quiet (a mute,
//! another's solo) lets go of every route it sent on, once; so does a stop.
//! A render has no ring, so it never plays hardware.

use phosphor_midi::out::{data_len, is_channel_message, OutEvent, OutKind, OutTx};

use super::groups::strip_volume;
use super::midi_out::{MidiRoute, OutBlock};
use super::AudioTrack;

/// Most distinct routes one track's layers are remembered on: every
/// layer, in the patch playing and the one ringing out.
const ROUTES: usize = crate::dream::MAX_LAYERS * 2;

/// What a track's hardware layers have sent on.
#[derive(Debug, Default)]
pub(super) struct LayerOut {
    routes: [Option<MidiRoute>; ROUTES],
    /// Whether the track was heard the last block it sent.
    heard: bool,
}

impl LayerOut {
    /// Remember `route`, once. One past [`ROUTES`] is not remembered:
    /// the layers of two patches cannot make one.
    fn note(&mut self, route: MidiRoute) {
        if self.routes.contains(&Some(route)) {
            return;
        }
        if let Some(free) = self.routes.iter_mut().find(|r| r.is_none()) {
            *free = Some(route);
        }
    }

    /// Let go of everything on every route sent on, at `at`.
    pub(super) fn release(&self, out: &mut OutTx, at: impl Fn(&MidiRoute) -> u64) {
        for route in self.routes.iter().flatten() {
            out.push(OutEvent { at: at(route), dest: route.port, kind: OutKind::Release { channel: route.channel } });
        }
    }
}

/// Every track's hardware-layer events for this block. One look a track
/// at its instrument's list, which is empty for all but a Dream patch with
/// a hardware layer; one push an event.
pub(super) fn send_layers(tracks: &mut [AudioTrack], out: &mut OutTx, block: &OutBlock) {
    for index in 0..tracks.len() {
        // Every other track leaves at the first look.
        let silent = tracks[index].instrument.as_ref().is_none_or(|i| i.routed_midi().is_empty());
        if silent && !tracks[index].layer_out.heard {
            continue;
        }
        let heard = strip_volume(tracks, index, block.any_solo).is_some();
        let track = &mut tracks[index];
        let Some(instrument) = track.instrument.as_ref() else { continue };
        let routed = instrument.routed_midi();
        if !heard {
            if std::mem::replace(&mut track.layer_out.heard, false) {
                track.layer_out.release(out, |r| block.at(0.0, r.latency_us));
            }
            continue;
        }
        if routed.is_empty() && !block.stopped {
            continue;
        }
        track.layer_out.heard = true;
        for sent in routed {
            let (route, ev) = (sent.route, sent.event);
            if !is_channel_message(ev.status) {
                continue;
            }
            track.layer_out.note(route);
            let status = (ev.status & 0xF0) | (route.channel & 0x0F);
            let message = [status, ev.data1 & 0x7F, ev.data2 & 0x7F];
            let at = block.at(f64::from(ev.sample_offset), route.latency_us);
            out.push(OutEvent::bytes(at, route.port, &message[..1 + data_len(status)]));
        }
        if block.stopped {
            track.layer_out.release(out, |r| block.at(0.0, r.latency_us));
        }
    }
}
