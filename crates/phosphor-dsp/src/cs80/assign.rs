//! The key assigner: which of the eight voices a key plays, the sustain
//! pedal, and where each key's own pressure goes.
//!
//! - A key struck again keeps its voice.
//! - A new key takes a silent voice; with none, the voice released longest
//!   ago; with every key down, the voice struck longest ago. (The original
//!   ignores a ninth key. A note that silently fails to sound reads as a
//!   fault in a DAW, so the oldest gives way here, as players expect.)
//! - The key-to-voice table ([`NoteVoices`]) sends a key's pressure to its
//!   voice in one step, and keeps the key through the release, so pressure
//!   still reaches a dying note.
//!
//! Every search here runs over the eight voices: bounded, no allocation.

use crate::note_voices::NoteVoices;

use super::globals::Globals;
use super::voice::Voice;

pub(super) const VOICES: usize = 8;

#[derive(Debug, Clone)]
pub(super) struct Assigner {
    table: NoteVoices<VOICES>,
    /// When each voice was last struck, and when last released.
    struck: [u64; VOICES],
    released: [u64; VOICES],
    clock: u64,
    /// The sustain pedal (CC 64), and which voices it is holding up.
    pedal: bool,
    pedalled: [bool; VOICES],
    /// The last key struck: polyphonic portamento glides every new note
    /// from it (E [GX p.48]).
    last: Option<u8>,
}

impl Assigner {
    pub(super) const fn new() -> Self {
        Self {
            table: NoteVoices::new(),
            struck: [0; VOICES],
            released: [0; VOICES],
            clock: 0,
            pedal: false,
            pedalled: [false; VOICES],
            last: None,
        }
    }

    /// Key `note` struck at `velocity` (0..1): the voice it went to.
    pub(super) fn note_on(&mut self, voices: &mut [Voice; VOICES], note: u8, velocity: f64, globals: &Globals) -> usize {
        if globals.sustain_two {
            voices.iter_mut().filter(|v| !v.gate).for_each(Voice::cut_sustain);
        }
        let voice = self.choose(voices, note);
        self.clock += 1;
        self.struck[voice] = self.clock;
        self.pedalled[voice] = false;
        self.table.assign(note, voice);
        voices[voice].strike(note, velocity, self.last, globals);
        self.last = Some(note);
        voice
    }

    /// Key `note` up: its voice releases, unless the pedal holds it.
    pub(super) fn note_off(&mut self, voices: &mut [Voice; VOICES], note: u8) {
        let Some(voice) = self.table.voice(note) else { return };
        if !voices[voice].gate || voices[voice].note != note {
            return;
        }
        if self.pedal {
            self.pedalled[voice] = true;
        } else {
            self.release(voices, voice);
        }
    }

    /// The sustain pedal down or up; up releases every key it held.
    pub(super) fn pedal(&mut self, voices: &mut [Voice; VOICES], down: bool) {
        self.pedal = down;
        if !down {
            for voice in 0..VOICES {
                if std::mem::take(&mut self.pedalled[voice]) {
                    self.release(voices, voice);
                }
            }
        }
    }

    /// A key's own pressure (0..1) to the voice playing it: one look-up.
    pub(super) fn key_pressure(&self, voices: &mut [Voice; VOICES], note: u8, pressure: f64) {
        if let Some(voice) = self.table.voice(note) {
            voices[voice].pressure_target = pressure;
        }
    }

    /// Every key up, as all-notes-off leaves the keyboard.
    pub(super) fn release_all(&mut self, voices: &mut [Voice; VOICES]) {
        self.pedal = false;
        self.pedalled = [false; VOICES];
        for voice in 0..VOICES {
            if voices[voice].gate {
                self.release(voices, voice);
            }
        }
    }

    /// A voice that has fallen silent gives up its key.
    pub(super) fn free(&mut self, voice: usize) {
        self.table.free(voice);
    }

    /// The voice the table says plays `note`.
    #[cfg(test)]
    pub(super) fn voice_of(&self, note: u8) -> Option<usize> {
        self.table.voice(note)
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    fn release(&mut self, voices: &mut [Voice; VOICES], voice: usize) {
        self.clock += 1;
        self.released[voice] = self.clock;
        voices[voice].release();
    }

    fn choose(&self, voices: &[Voice; VOICES], note: u8) -> usize {
        if let Some(again) = self.table.voice(note) {
            return again;
        }
        let oldest = |ages: &[u64; VOICES], pick: &dyn Fn(usize) -> bool| (0..VOICES).filter(|&v| pick(v)).min_by_key(|&v| ages[v]);
        oldest(&self.released, &|v| !voices[v].gate && voices[v].is_idle())
            .or_else(|| oldest(&self.released, &|v| !voices[v].gate))
            .or_else(|| oldest(&self.struck, &|_| true))
            .unwrap_or(0)
    }
}
