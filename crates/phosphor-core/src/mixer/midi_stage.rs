//! A track's MIDI stage: between the events assembled for a block and the
//! instrument that plays them — chord follow first, then the MIDI effects,
//! then any note-offs a flushed slot still owes.

use phosphor_plugin::MidiEvent;

use super::{sort_events_by_offset, AudioTrack};
use crate::midi_fx::{Follow, MidiFxContext};

impl AudioTrack {
    /// Offs for everything slot `from` and every slot after it is sounding,
    /// owed to the instrument: a device bypassed or taken out, and what the
    /// devices after it — an arp's pool — made of its notes. Real-time.
    pub(super) fn flush_midi_fx_from(&mut self, from: usize) {
        for slot in self.midi_fx.iter_mut().skip(from) {
            slot.fx.flush(&mut self.midi_fx_owed);
        }
    }

    /// Run this block's events through the follow stage and the MIDI
    /// effects. `scratch` is the mixer's one buffer for the layer: pass one
    /// is sequential, so one serves every track.
    pub(super) fn run_midi_stage(&mut self, ctx: &MidiFxContext<'_>, scratch: &mut Vec<MidiEvent>) {
        // ── Chord follow: before the MIDI effects ──
        //
        // The played notes bent onto the chord in force where each one
        // starts — the chord a device downstream harmonizes is already the
        // song's. Skipped outright when the track does not follow and
        // holds nothing through the stage, so a song without the chord
        // track renders exactly as it did. One binary search per note-on,
        // nothing allocated.
        let follow = Follow::from_u8(self.handle.config.follow.load(std::sync::atomic::Ordering::Relaxed));
        if follow != Follow::Off || !self.follower.is_idle() {
            scratch.clear();
            let tick_of = |offset| crate::pattern::tick_at_offset(ctx.first_tick, ctx.ticks_per_sample, offset);
            self.follower.process(follow, ctx.chords, &self.plugin_events, tick_of, scratch);
            refill(&mut self.plugin_events, scratch);
        }

        // ── MIDI effects: between the assembled events and the ears ──
        //
        // After the sort so every effect sees a correctly ordered list;
        // after the recorder so what lands in a clip is the played input,
        // never the generated output.
        if self.midi_fx.iter().any(|s| !s.bypassed) {
            for slot in self.midi_fx.iter_mut().filter(|s| !s.bypassed) {
                scratch.clear();
                slot.fx.process(&self.plugin_events, scratch, ctx);
                refill(&mut self.plugin_events, scratch);
            }
            if !self.plugin_events.is_empty() {
                sort_events_by_offset(&mut self.plugin_events);
            }
        }
        // What a left-hand or walking device holds, for its panel: one look
        // at four slots at most, one relaxed store for the chord, six for
        // the keys around it and one for the walk.
        let heard = self.midi_fx.iter().filter(|s| !s.bypassed).map(|s| s.fx.left_hand()).find(|&b| b != 0).unwrap_or(0);
        self.handle.left_hand.store(heard, std::sync::atomic::Ordering::Relaxed);
        let (slot, keys) = self
            .midi_fx
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.bypassed)
            .map(|(i, s)| (i, s.fx.hand_keys()))
            .find(|(_, k)| !k.is_empty())
            .unwrap_or_default();
        self.handle.hand_keys.store(keys, slot);
        let walk = self.midi_fx.iter().filter(|s| !s.bypassed).map(|s| s.fx.walk_word()).find(|&w| w != 0).unwrap_or(0);
        self.handle.walk.store(walk, std::sync::atomic::Ordering::Relaxed);
        // Offs owed by a flushed slot go in AFTER the chain, straight to
        // the instrument. Before it, an active arp would swallow them — it
        // consumes note events for its pool — and the very notes the flush
        // exists to close would hang forever.
        // They go in front, and the sort keeps order among equals, so an
        // off owed at offset 0 lands before a fresh on for the same key at
        // offset 0 rather than cutting it.
        if !self.midi_fx_owed.is_empty() {
            let before = self.plugin_events.len();
            for ev in self.midi_fx_owed.drain(..) {
                if self.plugin_events.len() < self.plugin_events.capacity() {
                    self.plugin_events.push(ev);
                }
            }
            let owed = self.plugin_events.len() - before;
            self.plugin_events.rotate_right(owed);
            sort_events_by_offset(&mut self.plugin_events);
        }
    }
}

/// Make `events` what a MIDI stage wrote into `from`, within the capacity
/// it already has — the hand-back every stage between the assembled events
/// and the instrument ends with.
fn refill(events: &mut Vec<MidiEvent>, from: &[MidiEvent]) {
    events.clear();
    let room = events.capacity();
    events.extend_from_slice(&from[..from.len().min(room)]);
}
