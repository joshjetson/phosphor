//! An instrument's own hardware layers out to their synths.
//!
//! A Dream patch can have a hardware synth as one of its layers: the patch
//! lists what that layer would play, each event with its route (see
//! [`phosphor_plugin::routed`]), and this pass stamps and pushes them the
//! way an external-synth track's notes go — the same clock, the same
//! compensation, the synth's own latency. A track that goes quiet (a mute,
//! another's solo) lets go of the notes it sent, once; so does a stop. It
//! lets go of its own notes only, one note-off each: an external-synth
//! track on the same port and channel keeps what it is playing. A render
//! has no ring, so it never plays hardware.

use phosphor_midi::out::{data_len, is_channel_message, OutEvent, OutKind, OutTx};

use super::groups::strip_volume;
use super::midi_out::{MidiRoute, OutBlock};
use super::AudioTrack;

/// Most distinct routes one track's layers are remembered on: every
/// layer, in the patch playing and those ringing out.
const ROUTES: usize = crate::dream::MAX_LAYERS * 4;

/// What a track's hardware layers have sounding, route by route.
#[derive(Debug, Default)]
pub(super) struct LayerOut {
    routes: [Option<MidiRoute>; ROUTES],
    /// The notes down on each route, a bit a key, and its pedal.
    notes: [u128; ROUTES],
    pedal: [bool; ROUTES],
    /// Whether the track was heard the last block it sent.
    heard: bool,
}

impl LayerOut {
    /// Note what one event leaves sounding on `route`. A route past
    /// [`ROUTES`] is not followed: the layers of every patch sounding
    /// cannot make one.
    fn follow(&mut self, route: MidiRoute, status: u8, data1: u8, data2: u8) {
        let at = match self.routes.iter().position(|r| *r == Some(route)) {
            Some(at) => at,
            None => match self.routes.iter().position(Option::is_none) {
                Some(free) => {
                    self.routes[free] = Some(route);
                    free
                }
                None => return,
            },
        };
        let key = 1u128 << (data1 & 0x7F);
        match status & 0xF0 {
            0x90 if data2 > 0 => self.notes[at] |= key,
            0x80 | 0x90 => self.notes[at] &= !key,
            0xB0 if data1 == 64 => self.pedal[at] = data2 >= 64,
            _ => {}
        }
    }

    /// End every note this track's layers have sounding, at `at`, and lift
    /// a pedal they hold: a note-off a note, on its own route.
    pub(super) fn release(&mut self, out: &mut OutTx, at: impl Fn(&MidiRoute) -> u64) {
        for slot in 0..ROUTES {
            let Some(route) = self.routes[slot] else { continue };
            let when = at(&route);
            let (notes, pedal) = (std::mem::take(&mut self.notes[slot]), std::mem::take(&mut self.pedal[slot]));
            for key in (0..128u8).filter(|k| notes & (1u128 << k) != 0) {
                out.push(OutEvent::bytes(when, route.port, &[0x80 | route.channel, key, 0]));
            }
            if pedal {
                out.push(OutEvent::bytes(when, route.port, &[0xB0 | route.channel, 64, 0]));
            }
        }
    }
}

impl LayerOut {
    /// The ring overflowed and an event may be lost, so what is sounding
    /// is no longer known: every channel the layers sent on lets go of
    /// everything, the safety net an external track's port gets too.
    pub(super) fn release_channels(&mut self, out: &mut OutTx, at: u64) {
        for route in self.routes.iter().flatten() {
            out.push(OutEvent { at, dest: route.port, kind: OutKind::Release { channel: route.channel } });
        }
        self.notes = [0; ROUTES];
        self.pedal = [false; ROUTES];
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
            let status = (ev.status & 0xF0) | (route.channel & 0x0F);
            let message = [status, ev.data1 & 0x7F, ev.data2 & 0x7F];
            track.layer_out.follow(route, status, message[1], message[2]);
            let at = block.at(f64::from(ev.sample_offset), route.latency_us);
            out.push(OutEvent::bytes(at, route.port, &message[..1 + data_len(status)]));
        }
        if block.stopped {
            track.layer_out.release(out, |r| block.at(0.0, r.latency_us));
        }
    }
}
