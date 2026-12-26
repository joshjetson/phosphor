//! Which voice a key plays: poly up to the panel's voice count, or one
//! voice for mono and legato, the sustain pedal, the glide, and where each
//! key's own pressure goes.
//!
//! - A key struck again keeps its voice.
//! - A new key takes a silent voice; with none, the quietest one already
//!   released; with every key down, the one struck longest ago. No control
//!   for this: no wavetable synth a player knows asks them to think about it.
//! - Mono and legato play one voice from a stack of the keys held, the
//!   newest sounding; letting it go returns to the one held before. Mono
//!   starts its envelopes again on every key, legato only after silence.
//! - The glide runs from the last note struck, in a fixed time; "legato"
//!   glides only between keys that overlap.
//!
//! Every search runs over sixteen voices or sixteen held keys: bounded, no
//! allocation.

use crate::note_voices::NoteVoices;

use super::voice::Voice;

/// The most voices: the panel's poly control's top.
pub const MAX_VOICES: usize = super::panel::MAX_POLY;

/// The panel's voice mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceMode {
    Poly,
    Mono,
    Legato,
}

impl VoiceMode {
    pub const ALL: [Self; 3] = [Self::Poly, Self::Mono, Self::Legato];
    pub const LABELS: [&'static str; 3] = ["poly", "mono", "legato"];
}

/// What a key needs from the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub poly: usize,
    pub mode: VoiceMode,
    /// The glide's time in seconds, zero for none.
    pub glide: f64,
    /// Glide only between keys that overlap.
    pub glide_legato: bool,
}

/// A key's strike, as the assigner tells a voice: what to play and how to
/// arrive at it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strike {
    pub note: u8,
    pub velocity: f64,
    /// The pitch to glide from, and the glide's rate in semitones a second.
    pub glide: Option<(f64, f64)>,
    /// Start the envelopes and LFOs again (a new articulation), or carry on
    /// (legato).
    pub retrigger: bool,
}

#[derive(Debug, Clone)]
pub struct Assigner {
    table: NoteVoices<MAX_VOICES>,
    struck: [u64; MAX_VOICES],
    clock: u64,
    pedal: bool,
    pedalled: [bool; MAX_VOICES],
    /// The keys held in mono and legato, oldest first.
    held: [u8; MAX_VOICES],
    held_count: usize,
    /// The last note struck, the pitch a glide starts from.
    last: Option<u8>,
}

impl Default for Assigner {
    fn default() -> Self {
        Self::new()
    }
}

impl Assigner {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            table: NoteVoices::new(),
            struck: [0; MAX_VOICES],
            clock: 0,
            pedal: false,
            pedalled: [false; MAX_VOICES],
            held: [0; MAX_VOICES],
            held_count: 0,
            last: None,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Key `note` down at `velocity` (0..1): the voice it plays and how.
    pub fn note_on(&mut self, voices: &[Voice; MAX_VOICES], note: u8, velocity: f64, p: &Playing) -> (usize, Strike) {
        let overlapping = match p.mode {
            VoiceMode::Poly => voices[..p.poly.clamp(1, MAX_VOICES)].iter().any(Voice::is_held),
            _ => self.held_count > 0,
        };
        let voice = match p.mode {
            VoiceMode::Poly => self.choose(voices, note, p.poly.clamp(1, MAX_VOICES)),
            VoiceMode::Mono | VoiceMode::Legato => {
                self.hold(note);
                0
            }
        };
        let gliding = p.glide > 0.0 && (!p.glide_legato || overlapping);
        let glide = self.last.filter(|_| gliding).map(|from| (f64::from(from), (f64::from(note) - f64::from(from)).abs() / p.glide));
        let retrigger = !(p.mode == VoiceMode::Legato && overlapping && voices[voice].is_held());
        self.clock += 1;
        self.struck[voice] = self.clock;
        self.pedalled[voice] = false;
        self.table.assign(note, voice);
        self.last = Some(note);
        (voice, Strike { note, velocity, glide, retrigger })
    }

    /// Key `note` up. In poly its voice releases (unless the pedal holds
    /// it); in mono and legato the voice goes back to the key held before,
    /// if one is, and releases if none is.
    pub fn note_off(&mut self, voices: &mut [Voice; MAX_VOICES], note: u8, p: &Playing) -> Option<(usize, Strike)> {
        if p.mode != VoiceMode::Poly {
            let sounding = self.held_count > 0 && self.held[self.held_count - 1] == note;
            self.unhold(note);
            if sounding && self.held_count > 0 {
                let back = self.held[self.held_count - 1];
                self.table.assign(back, 0);
                let glide = (p.glide > 0.0).then(|| (f64::from(note), (f64::from(back) - f64::from(note)).abs() / p.glide));
                self.last = Some(back);
                return Some((0, Strike { note: back, velocity: voices[0].velocity, glide, retrigger: p.mode == VoiceMode::Mono }));
            }
            if self.held_count > 0 {
                return None;
            }
        }
        let voice = self.table.voice(note)?;
        if voices[voice].is_held() && voices[voice].note == note {
            if self.pedal {
                self.pedalled[voice] = true;
            } else {
                voices[voice].release();
            }
        }
        None
    }

    /// The sustain pedal down or up; up releases every key it held.
    pub fn pedal(&mut self, voices: &mut [Voice; MAX_VOICES], down: bool) {
        self.pedal = down;
        if !down {
            for (voice, held) in voices.iter_mut().zip(self.pedalled.iter_mut()) {
                if std::mem::take(held) {
                    voice.release();
                }
            }
        }
    }

    /// The voice playing `note`, for its own pressure.
    #[must_use]
    pub fn voice_of(&self, note: u8) -> Option<usize> {
        self.table.voice(note)
    }

    /// Every key up, as all-notes-off leaves the keyboard.
    pub fn release_all(&mut self, voices: &mut [Voice; MAX_VOICES]) {
        self.pedal = false;
        self.pedalled = [false; MAX_VOICES];
        self.held_count = 0;
        voices.iter_mut().filter(|v| v.is_held()).for_each(Voice::release);
    }

    /// A voice that has fallen silent gives up its key.
    pub fn free(&mut self, voice: usize) {
        self.table.free(voice);
    }

    fn hold(&mut self, note: u8) {
        self.unhold(note);
        if self.held_count == MAX_VOICES {
            self.held.copy_within(1.., 0);
            self.held_count -= 1;
        }
        self.held[self.held_count] = note;
        self.held_count += 1;
    }

    fn unhold(&mut self, note: u8) {
        if let Some(at) = self.held[..self.held_count].iter().position(|&n| n == note) {
            self.held.copy_within(at + 1..self.held_count, at);
            self.held_count -= 1;
        }
    }

    fn choose(&self, voices: &[Voice; MAX_VOICES], note: u8, poly: usize) -> usize {
        if let Some(again) = self.table.voice(note).filter(|&v| v < poly) {
            return again;
        }
        let pool = 0..poly;
        if let Some(free) = pool.clone().find(|&v| voices[v].is_idle()) {
            return free;
        }
        let quietest = pool.clone().filter(|&v| !voices[v].is_held()).min_by(|&a, &b| voices[a].loudness().total_cmp(&voices[b].loudness()));
        quietest.or_else(|| pool.min_by_key(|&v| self.struck[v])).unwrap_or(0)
    }
}
