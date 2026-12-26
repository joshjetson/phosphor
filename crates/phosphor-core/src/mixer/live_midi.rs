//! Live MIDI on its way into the mix: which messages reach a plugin, and
//! how far back in song time a note was really struck.
//!
//! Moved out of the mixer's own file whole; the block that drains the
//! messages is in [`super::process`].

use super::*;

/// The oldest arrival stamp the recorder will believe, in microseconds.
/// Two blocks at the largest common buffer size (2048 frames at 44.1k is
/// about 46ms) plus headroom. A stamp older than this is not a note that
/// waited — it is a clock from another domain, a stale ring, or a hand-built
/// message, and the honest fallback is the block edge, exactly as before.
pub(super) const MAX_EVENT_AGE_MICROS: u64 = 120_000;

/// How many ticks into the past an event actually happened, from its
/// arrival stamp. Zero whenever the stamp is missing or unbelievable, which
/// makes the correction strictly opt-in: only messages stamped by the
/// receipt site move off the block edge.
pub(super) fn event_age_ticks(
    received_micros: Option<u64>,
    drain_micros: u64,
    ticks_per_sample: f64,
    sample_rate: u32,
) -> i64 {
    let Some(stamp) = received_micros else { return 0 };
    let age_micros = drain_micros.saturating_sub(stamp);
    if age_micros > MAX_EVENT_AGE_MICROS {
        return 0;
    }
    ticks_in_micros(age_micros, ticks_per_sample, sample_rate)
}

/// How many song ticks go by in `micros` of real time — the recorder's
/// arithmetic for walking an arrival stamp back to where it was played,
/// shared with the app's capture of what was played while not recording
/// (`phosphor_app::capture`) so the two place a note the same way.
#[must_use]
pub fn ticks_in_micros(micros: u64, ticks_per_sample: f64, sample_rate: u32) -> i64 {
    let frames = micros as f64 * sample_rate as f64 / 1_000_000.0;
    (frames * ticks_per_sample) as i64
}

/// The plugins' delay in song ticks: how far behind the song the player
/// heard the mix they kept time with. See [`compensation`].
#[must_use]
pub fn delay_ticks(frames: usize, ticks_per_sample: f64) -> i64 {
    (frames as f64 * ticks_per_sample).round() as i64
}

/// Which live MIDI messages reach a plugin.
///
/// Channel pressure is here because instruments route it: the Prophet-6 has
/// an aftertouch section with six destinations and an amount that reads as
/// bipolar, and every one of its 500 factory programs stores a setting for
/// it. It is a two-byte message, so `raw[2]` is whatever the parser left
/// there and a plugin reads the pressure from `data1`, as the MIDI
/// specification puts it.
///
/// Polyphonic key pressure is here too: one key's pressure for the voice
/// playing that key. Hosted plugins take it as their own per-note pressure
/// (CLAP's note expression, VST3's poly pressure event). No built-in
/// instrument has a per-key destination yet — none of the machines they
/// model pressed each voice on its own — so each ignores the status, as
/// every instrument ignores what it does not play. Nothing is turned into
/// channel pressure behind the player's back.
pub fn midi_to_plugin_event(msg: &MidiMessage) -> Option<MidiEvent> {
    use phosphor_midi::message::MidiMessageType;
    match msg.message_type {
        MidiMessageType::NoteOn { .. }
        | MidiMessageType::NoteOff { .. }
        | MidiMessageType::ControlChange { .. }
        | MidiMessageType::PitchBend { .. }
        | MidiMessageType::ChannelPressure { .. }
        | MidiMessageType::PolyPressure { .. } => Some(MidiEvent {
            sample_offset: 0,
            status: msg.raw[0],
            data1: msg.raw[1],
            data2: msg.raw[2],
        }),
        _ => None,
    }
}
