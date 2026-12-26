//! The assigner: which of the six voices a key plays, by the switch.
//!
//! - **POLY 1**: the lowest-numbered voice whose key is up, so a line
//!   played one note at a time stays on voice 1 and each note cuts the last
//!   one's release. A key struck again keeps its voice.
//! - **POLY 2**: the next voice round, 1 to 6, passing over voices whose
//!   keys are down, so every release rings on.
//! - **UNISON**: all six voices on the newest key. Letting it go returns to
//!   the key held before it without starting the envelope again; letting
//!   the last one go releases all six. No loudness correction, as on the
//!   instrument, which is louder in unison.
//!
//! Sources: the service manual's test mode ("poly1 voice is assigned
//! restarting from first free available", "poly2 voice rotate always from 1
//! to 6"). Everything here is bounded: six voices and sixteen keys, with no
//! allocation.

use super::firmware::{Firmware, VOICES};
use super::panel::Assign;

/// How many keys are remembered for unison to return to.
const MAX_HELD: usize = 16;

/// The keys down, oldest first.
#[derive(Debug, Clone, Copy)]
struct HeldKeys {
    keys: [u8; MAX_HELD],
    len: usize,
}

impl HeldKeys {
    const fn new() -> Self {
        Self { keys: [0; MAX_HELD], len: 0 }
    }

    fn press(&mut self, note: u8) {
        self.release(note);
        if self.len == MAX_HELD {
            // Forget the oldest: a seventeenth key is a stretch of a hand.
            self.keys.copy_within(1.., 0);
            self.len -= 1;
        }
        self.keys[self.len] = note;
        self.len += 1;
    }

    fn release(&mut self, note: u8) {
        if let Some(at) = self.keys[..self.len].iter().position(|&k| k == note) {
            self.keys.copy_within(at + 1..self.len, at);
            self.len -= 1;
        }
    }

    fn newest(&self) -> Option<u8> {
        self.len.checked_sub(1).map(|last| self.keys[last])
    }
}

#[derive(Debug, Clone)]
pub(super) struct Assigner {
    held: HeldKeys,
    /// POLY 2's place in its round.
    next: usize,
    /// When each voice was last given a key, for taking the oldest when
    /// every key is down.
    ages: [u64; VOICES],
    clock: u64,
}

impl Assigner {
    pub(super) const fn new() -> Self {
        Self { held: HeldKeys::new(), next: 0, ages: [0; VOICES], clock: 0 }
    }

    /// Whether any key is down.
    pub(super) fn any_held(&self) -> bool {
        self.held.len > 0
    }

    pub(super) fn note_on(&mut self, mode: Assign, cpu: &mut Firmware, note: u8) {
        self.held.press(note);
        match mode {
            Assign::Unison => (0..VOICES).for_each(|voice| cpu.key_on(voice, note, true)),
            Assign::Poly1 | Assign::Poly2 => {
                let voice = self.voice_for(mode, cpu, note);
                self.clock += 1;
                self.ages[voice] = self.clock;
                cpu.key_on(voice, note, true);
            }
        }
    }

    pub(super) fn note_off(&mut self, mode: Assign, cpu: &mut Firmware, note: u8) {
        let was_newest = self.held.newest() == Some(note);
        self.held.release(note);
        match (mode, self.held.newest()) {
            (Assign::Unison, Some(back)) => {
                if was_newest {
                    (0..VOICES).for_each(|voice| cpu.key_on(voice, back, false));
                }
            }
            (Assign::Unison, None) => (0..VOICES).for_each(|voice| cpu.key_off(voice)),
            _ => {
                for voice in 0..VOICES {
                    let v = &cpu.voices[voice];
                    if v.gate && v.note == note {
                        cpu.key_off(voice);
                    }
                }
            }
        }
    }

    /// Every key up, as all-notes-off leaves the keyboard.
    pub(super) fn release_all(&mut self, cpu: &mut Firmware) {
        self.held = HeldKeys::new();
        (0..VOICES).for_each(|voice| cpu.key_off(voice));
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new();
    }

    fn voice_for(&mut self, mode: Assign, cpu: &Firmware, note: u8) -> usize {
        let held = |voice: usize| cpu.voices[voice].gate;
        if let Some(again) = (0..VOICES).find(|&v| held(v) && cpu.voices[v].note == note) {
            return again;
        }
        match mode {
            // Round from where the last note left off; with every key down,
            // the next in the round is the one taken.
            Assign::Poly2 => {
                let voice = (0..VOICES).map(|k| (self.next + k) % VOICES).find(|&v| !held(v)).unwrap_or(self.next);
                self.next = (voice + 1) % VOICES;
                voice
            }
            // The lowest free; with every key down, the oldest.
            _ => (0..VOICES)
                .find(|&v| !held(v))
                .unwrap_or_else(|| (0..VOICES).min_by_key(|&v| self.ages[v]).unwrap_or(0)),
        }
    }
}
