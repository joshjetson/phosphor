//! A track's notes out to a hardware synth.
//!
//! An external-synth track plays nothing itself: what its instrument would
//! have been handed — clip notes and controller lanes, live keys, the MIDI
//! effects' output — goes out of a MIDI port instead, on the track's
//! channel. The events are the very list a built-in synth plays, read after
//! the block's sound is made, so a hardware synth hears exactly what an
//! internal one would have: the same notes, the same offs on a stop, a
//! jump or the loop's wrap.
//!
//! Each event is stamped with the moment its sample is heard: the block's
//! start ([`super::count_in::Callback::out_micros`]), how far the mix is
//! held back for the plugins' delay, and its place in the block. A synth
//! that sounds late by its own latency is sent that much earlier; the rest
//! of the mix is held back to make room, as for a plugin with a delay (the
//! front end counts the track's latency into the compensation plan). The
//! stamps go onto the sender's ring — see [`phosphor_midi::out`] — and
//! nothing here ever waits.
//!
//! A muted track, or one silenced by another's solo, sends nothing, and
//! what it had sounding is ended the block it goes quiet. A stop ends what
//! is sounding too, after the offs the stop already sends.

use phosphor_midi::out::{data_len, is_channel_message, OutEvent, OutKind, OutTx, ALL_CHANNELS, CLOCK};

use super::clock_out::ClockBlock;
use super::{groups::strip_volume, AudioTrack};

/// Where a track's notes go: the one route type, shared with an
/// instrument's own hardware layers (see [`phosphor_plugin::routed`]).
pub use phosphor_plugin::routed::MidiRoute;

/// What one block's MIDI out is stamped against.
pub(super) struct OutBlock {
    /// When the block's first frame is heard, before the compensation.
    pub(super) start_us: f64,
    /// How far the mix is held back, in frames.
    pub(super) pdc: usize,
    pub(super) sample_rate: u32,
    pub(super) any_solo: bool,
    /// Whether the song stopped this block.
    pub(super) stopped: bool,
}

impl OutBlock {
    /// When `frames` frames into the block — fractions allowed — is heard,
    /// held back by the compensation and moved by `latency_us`.
    pub(super) fn at(&self, frames: f64, latency_us: i32) -> u64 {
        let rate = f64::from(self.sample_rate.max(1));
        let at = self.start_us + (self.pdc as f64 + frames) * 1e6 / rate - f64::from(latency_us);
        at.max(0.0) as u64
    }
}

impl super::Mixer {
    /// This part of the callback's MIDI out: the routed tracks' events and
    /// the clock, stamped for when it is heard and pushed to the sender.
    /// Nothing without the ring — on a render, always.
    pub(super) fn send_midi_out(&mut self, clock: ClockBlock<'static>, any_solo: bool, (stopped, counting): (bool, bool)) {
        let Some(out) = self.midi_out.as_mut() else { return };
        let rate = f64::from(self.sample_rate.max(1));
        let block = OutBlock {
            start_us: self.callback.out_micros + self.callback.at as f64 * 1e6 / rate,
            pdc: self.pdc_total,
            sample_rate: self.sample_rate,
            any_solo,
            stopped,
        };
        // The safety net under a full ring: an event it had no room for
        // may have been a note's off, so every routed track's port lets go
        // of everything — at the next chance, retried until it fits.
        let dropped = out.dropped();
        if dropped != self.out_state.dropped_seen {
            for route in self.tracks.iter().filter_map(|t| t.midi_route) {
                out.push(OutEvent { at: block.at(0.0, 0), dest: route.port, kind: OutKind::Release { channel: ALL_CHANNELS } });
            }
            for track in &mut self.tracks {
                track.layer_out.release_channels(out, block.at(0.0, 0));
            }
            // Answered only once every release fitted.
            if out.dropped() == dropped {
                self.out_state.dropped_seen = dropped;
            }
        }
        send_tracks(&mut self.tracks, out, &block);
        super::layer_out::send_layers(&mut self.tracks, out, &block);
        // Following a clock, the song plays at one tempo at a time, as the
        // master sets it: the map's tempos are not the song's then.
        let mapped = !self.tempo_map.is_constant() && !self.follow.on();
        let clock = ClockBlock { map: mapped.then_some(&*self.tempo_map), ..clock };
        self.midi_clock.block(&clock, &mut |frame, message| {
            out.push(OutEvent::bytes(block.at(frame, 0), CLOCK, message));
        });
        // Busy while the song plays or counts in, while the clock runs
        // stopped, and for a second after anything was pushed: the sender
        // stays awake through all of it, and sleeps once it is over.
        let state = &mut self.out_state;
        let active = clock.playing || counting || (self.midi_clock.on && self.midi_clock.always) || out.pushes() != state.pushes;
        state.pushes = out.pushes();
        let frames = clock.frames as u64;
        state.hold = if active { u64::from(self.sample_rate) } else { state.hold.saturating_sub(frames) };
        out.set_busy(state.hold > 0);
    }
}

/// What the MIDI out keeps between blocks, beside the ring.
#[derive(Debug, Default)]
pub(super) struct OutState {
    /// The ring's dropped count when the safety net last answered it.
    pub(super) dropped_seen: u64,
    /// The ring's push count at the end of the last block.
    pub(super) pushes: u64,
    /// Frames the sender is still to stay awake for.
    pub(super) hold: u64,
}

/// Send every routed track's events for this block. One look per track;
/// for a track with a route, one push per event.
pub(super) fn send_tracks(tracks: &mut [AudioTrack], out: &mut OutTx, block: &OutBlock) {
    for index in 0..tracks.len() {
        let Some(route) = tracks[index].midi_route else { continue };
        let heard = strip_volume(tracks, index, block.any_solo).is_some();
        let track = &mut tracks[index];
        let release = OutEvent { at: block.at(0.0, route.latency_us), dest: route.port, kind: OutKind::Release { channel: route.channel } };
        if !heard {
            if std::mem::replace(&mut track.midi_heard, false) {
                out.push(release);
            }
            continue;
        }
        track.midi_heard = true;
        send_mix(track, route, out, block);
        for ev in &track.plugin_events {
            if !is_channel_message(ev.status) {
                continue;
            }
            let status = (ev.status & 0xF0) | route.channel;
            let message = [status, ev.data1 & 0x7F, ev.data2 & 0x7F];
            let at = block.at(f64::from(ev.sample_offset), route.latency_us);
            out.push(OutEvent::bytes(at, route.port, &message[..1 + data_len(status)]));
        }
        if block.stopped {
            out.push(release);
        }
    }
}

/// The MIDI volume (CC 7) a fader at linear `gain` sends: the General MIDI
/// curve, where the synth's gain is the square of the value's share of
/// 127 — so the fader's unity is 127, and −6 dB is 90. A fader past unity
/// stays at 127, the most a synth takes.
#[must_use]
pub fn volume_cc(gain: f32) -> u8 {
    (127.0 * gain.max(0.0).sqrt()).round().min(127.0) as u8
}

/// The MIDI pan (CC 10) a pan of −1 (left) to 1 (right) sends: 0 to 127,
/// the centre 64.
#[must_use]
pub fn pan_cc(pan: f32) -> u8 {
    ((pan.clamp(-1.0, 1.0) + 1.0) * 63.5).round() as u8
}

/// A routed track's fader and pan as CC 7 and CC 10, sent when either has
/// moved since the last one sent — by the player, a lane or an LFO — and
/// only then: the route's first block takes them in without a word, so
/// opening a song or pressing play never changes the volume set on the
/// synth. Each controller goes out at most once per [`MIX_GAP_US`], so a
/// fast LFO cannot fill a five-pin cable, whose three bytes take a
/// millisecond; a value held back is sent once the gap is up, so the last
/// one always arrives. A few comparisons a block.
fn send_mix(track: &mut AudioTrack, route: MidiRoute, out: &mut OutTx, block: &OutBlock) {
    let Some(gains) = track.lfos.last_gains() else { return };
    let now = [volume_cc(gains.volume), pan_cc(gains.pan)];
    let Some(sent) = track.midi_mix.as_mut() else {
        track.midi_mix = Some(MixSent { value: now, at: [0; 2] });
        return;
    };
    let status = 0xB0 | route.channel;
    let at = block.at(0.0, route.latency_us);
    for (i, controller) in [7u8, 10].into_iter().enumerate() {
        if now[i] != sent.value[i] && at.saturating_sub(sent.at[i]) >= MIX_GAP_US {
            out.push(OutEvent::bytes(at, route.port, &[status, controller, now[i]]));
            sent.value[i] = now[i];
            sent.at[i] = at;
        }
    }
}

/// The least time between two sends of one controller, in microseconds:
/// about what three bytes take on a five-pin MIDI cable.
pub(super) const MIX_GAP_US: u64 = 1_000;

/// The CC 7 and CC 10 a routed track last sent, and when.
#[derive(Debug, Clone, Copy)]
pub(super) struct MixSent {
    pub(super) value: [u8; 2],
    pub(super) at: [u64; 2],
}

/// A route is going or changing: whatever it has sounding is cut at once,
/// and nothing still waiting for it is sent.
pub(super) fn cut(out: Option<&mut OutTx>, route: Option<MidiRoute>) {
    if let (Some(out), Some(route)) = (out, route) {
        out.push(OutEvent { at: 0, dest: route.port, kind: OutKind::Cut { channel: route.channel } });
    }
}

/// The panic: every port, every channel.
pub(super) fn panic(out: Option<&mut OutTx>) {
    if let Some(out) = out {
        out.push(OutEvent { at: 0, dest: 0, kind: OutKind::Panic });
    }
}
