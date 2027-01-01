//! A layer's hold: its notes keep sounding after the keys let go — a pad
//! under one hand while the other plays — the way a Kronos's hold and an
//! arpeggiator's latch behave.
//!
//! - A key let go on a held layer leaves its note sounding, latched.
//! - The first key of a new chord — a key pressed while none of that
//!   layer's keys is down — lets the latched notes go first, so the new
//!   chord replaces the old; keys added while one is still down add to it.
//! - A held note played again sounds again (the press ends it first, as
//!   any key pressed twice does).
//! - The pedal means nothing to a held layer: it is already held.
//! - The latched notes are let go when hold is turned off, when the song
//!   stops, on all notes off, and when the patch is switched — the one
//!   case a switch does not let a note ring on, as nothing would be left to
//!   end it.
//!
//! What each layer was sent for each key is the host's `held` table, so a
//! latched note is an entry whose key is no longer down. Two bitsets a
//! layer keep that in constant time: the keys whose notes sound, and the
//! keys down now.

use phosphor_plugin::MidiEvent;

use super::host::DreamHost;
use super::MAX_LAYERS;

impl DreamHost {
    /// Whether layer `layer` of the current patch holds its notes.
    pub(super) fn holds(&self, layer: usize) -> bool {
        self.zones[layer].hold
    }

    /// Let go of every note patch `patch`'s layer `layer` has latched —
    /// sounding, its key up — at `ev`'s frame. One step a latched note:
    /// the set bits of a 128-bit mask, nothing walked for the rest.
    pub(super) fn release_latched(&mut self, ev: &MidiEvent, patch: usize, layer: usize) {
        let mut latched = self.sounding[patch][layer] & !self.down[patch][layer];
        while latched != 0 {
            let key = latched.trailing_zeros() as usize;
            latched &= latched - 1;
            self.end(ev, patch, key, layer, 0);
        }
    }

    /// End key `key`'s note on patch `patch`'s layer `layer`, when it has
    /// one: its entry cleared, its note-off sent.
    pub(super) fn end(&mut self, ev: &MidiEvent, patch: usize, key: usize, layer: usize, velocity: u8) {
        let sent = std::mem::take(&mut self.held[patch][key][layer]);
        self.sounding[patch][layer] &= !(1u128 << key);
        if sent != 0 {
            self.held_count[patch] -= 1;
            self.push(patch, layer, ev, 0x80, sent - 1, velocity);
        }
    }

    /// The releases asked for since the last block — hold turned off, a
    /// patch switched away from — sent at its first frame.
    pub(super) fn release_asked(&mut self) {
        let at = MidiEvent { sample_offset: 0, status: 0, data1: 0, data2: 0 };
        for patch in 0..self.unlatch.len() {
            let layers = std::mem::take(&mut self.unlatch[patch]);
            for layer in (0..MAX_LAYERS).filter(|l| layers & (1 << l) != 0) {
                self.release_latched(&at, patch, layer);
            }
        }
    }

    /// The layers of the current patch that hold, as a mask: what a patch
    /// switched away from must let go of.
    pub(super) fn hold_mask(&self) -> u8 {
        (0..MAX_LAYERS).filter(|&l| self.holds(l)).fold(0, |mask, l| mask | 1 << l)
    }
}
