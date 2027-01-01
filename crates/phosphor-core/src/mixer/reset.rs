//! The panic and the reset: everything sounding stopped, every tail cut,
//! every recording kept — or, with the playground playing, the song's half
//! of that only.
//!
//! Moved out of the mixer's own file whole.

use super::*;

impl Mixer {
    pub fn reset_all(&mut self) {
        self.reset(false);
    }

    /// The engine's panic flag, which the song's stop raises as well as
    /// the panic key. The queue is taken first, so a playground stop sent
    /// with a panic lands before it. With the playground still playing,
    /// this is the song stopping: the decks, the tracks they hold, and the
    /// buses and master they play through are spared, and the block is
    /// rendered as usual — the design has the decks play on while the song
    /// is stopped. Otherwise everything is reset. Answers whether it was
    /// spared.
    pub fn panic(&mut self) -> bool {
        let _ = self.drain_commands();
        let spare = self.playground.playing();
        self.reset(spare);
        spare
    }

    fn reset(&mut self, spare_playground: bool) {
        // The panic stops the playground's decks too: a loop still running
        // after the panic key is the sound it exists to stop.
        if !spare_playground {
            self.playground.reset();
            self.cue_frames = 0;
        }
        let takes = &mut self.clip_tx;
        let tempo_map = &self.tempo_map;
        let retire = self.retire.as_ref();
        for track in &mut self.tracks {
            if spare_playground && self.playground.holds_arrangement(track.id) {
                continue;
            }
            if let Some(ref mut inst) = track.instrument {
                inst.reset();
            }
            // A panic kills the tails too. A reverb still ringing after the
            // instruments have been silenced is exactly the sound the panic
            // key exists to stop.
            track.chain.reset();
            // What the track's delay line holds back is a tail as much as a
            // reverb's — and the effects it waits for have just let go of
            // theirs, so it stays in step with them.
            if let Some(line) = track.pdc.as_mut() {
                line.silence();
            }
            for line in track.feed_pdc.iter_mut().flatten() {
                line.silence();
            }
            // And the MIDI effects drop their state silently — a latched arp
            // still firing note-ons a millisecond after the panic is the
            // worst possible version of a panic that does not panic.
            for slot in &mut track.midi_fx {
                slot.fx.reset();
            }
            track.midi_fx_owed.clear();
            track.follower.reset();
            // The instrument has let go of every live key and pedal with
            // its reset, so the book of them goes too: a key coming up
            // after the panic has nothing left to end.
            track.live.clear();
            // A synth on the track's MIDI out is reset the only way it can
            // be: whatever was sent to it is ended, and nothing still on
            // its way is sent.
            midi_out::cut(self.midi_out.as_mut(), track.midi_route);
            track.midi_heard = false;
            // A panic is a hard cut, and an audio clip's is no exception:
            // the engine sends silence for the block the panic lands on —
            // the instruments' tails and the reverb's are cut the same
            // way — so a 5 ms fade owed after it would be sound coming
            // back out of that silence, a second click rather than none.
            // A stop that is not a panic (an export's end, a pause from a
            // controller) still fades; see `audio_clips`.
            track.playhead.reset();
            track.stop_recording_audio(f64::from(self.sample_rate));
            track.handle.vu.set(0.0, 0.0);
            // Commit any active recording before resetting (don't lose overdubs)
            if track.record_buf.is_active() && track.was_recording {
                let end_tick = track.last_record_tick.max(0);
                takes.hand_on(track, end_tick, tempo_map, retire);
            } else if track.record_buf.is_active() {
                track.record_buf.discard();
            }
            track.was_recording = false;
            // A panic resets the instruments underneath the sequencer, so the
            // notes it is holding are already gone: the table is dropped
            // rather than sounded, which would only send offs to voices that
            // no longer exist.
            if let Some(ref mut player) = track.pattern {
                player.silence();
            }
        }
        self.last_window = None;
        self.key_listen = None;
        self.metronome.reset();
        if spare_playground {
            return;
        }
        if let Some(line) = self.direct_pdc.as_mut() {
            line.silence();
        }
        for bus in &mut self.returns {
            bus.chain.reset();
            if let Some(line) = bus.pdc.as_mut() {
                line.silence();
            }
            bus.buf_l.fill(0.0);
            bus.buf_r.fill(0.0);
            bus.dirty = false;
            if let Some(handle) = &bus.handle {
                handle.vu.set(0.0, 0.0);
            }
        }
        self.master_chain.reset();
        if let Some(handle) = &self.master_handle {
            handle.vu.set(0.0, 0.0);
        }
        self.limiter.reset();
        self.limiter_gr.reset();
        self.limiter_gr_meter.reset();
    }
}
