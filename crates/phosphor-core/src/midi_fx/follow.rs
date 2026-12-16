//! Chord follow: a track's notes bent onto the chord track as they play.
//!
//! Applied the way a MIDI effect is — to the track's assembled events,
//! live playing, pattern steps and clips alike, before the track's own
//! MIDI effects — and for the same reason: what is recorded is what was
//! played, so changing a chord tomorrow changes what yesterday's take
//! sounds like, and `c` prints the result when the player wants it fixed.
//!
//! Three ways to follow, each a function of the note and the chord in
//! force when it starts:
//!
//! * **scale** — a note already in the chord's scale stays; any other
//!   moves to the nearest scale tone. Where there is no chord, the song's
//!   key is the scale; with neither, the note plays as it came.
//! * **chords** — every note moves to the nearest chord tone.
//! * **voicing** — notes struck together are re-voiced onto the chord with
//!   the least movement: the lowest takes the chord's bass, the rest the
//!   nearest chord tones above it, spread across the chord before any
//!   tone is doubled. A lone note follows as in chords.
//!
//! Every mode keeps the octave as far as it can and sends a tie down, so
//! the same input always comes out the same. A note keeps the pitch it
//! started with until its key is released — a chord change under a held
//! pad does not re-strike it — and that is what the 128-entry book below
//! is for: each key's off closes exactly the pitch its on opened, across
//! any chord change, with no allocation.

use phosphor_plugin::MidiEvent;

use crate::chord_map::{nearest_in, ChordMap, ChordTones};

/// How a track follows the chord track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Follow {
    #[default]
    Off,
    Scale,
    Chords,
    Voicing,
}

impl Follow {
    /// Every mode, in the order the panel steps through them.
    pub const ALL: [Follow; 4] = [Follow::Off, Follow::Scale, Follow::Chords, Follow::Voicing];

    /// The byte the track's atomic carries and the session stores.
    #[must_use]
    pub fn to_u8(self) -> u8 {
        self as u8
    }

    /// The mode a byte names; anything unknown is off, so a file from a
    /// newer build never bends notes it should not.
    #[must_use]
    pub fn from_u8(value: u8) -> Self {
        Self::ALL.get(usize::from(value)).copied().unwrap_or(Self::Off)
    }

    /// The word the panel shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Scale => "scale",
            Self::Chords => "chords",
            Self::Voicing => "voicing",
        }
    }

    /// The three-letter tag a track's strip shows; nothing when off, so a
    /// track that does not follow pays no columns for it.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::Scale => "scl",
            Self::Chords => "chd",
            Self::Voicing => "vce",
        }
    }
}

/// A key with no pitch in the book.
const SILENT: u8 = 0xFF;

/// The most notes one struck chord is voiced as a group; past it, notes
/// follow one by one. Ten fingers and a margin.
const MAX_GROUP: usize = 16;

/// How far apart, in ticks, the notes of one struck chord may land and
/// still be voiced together: a sixty-fourth note, about fifteen
/// milliseconds at 120 — a rolled hand, not a second chord.
pub const GROUP_TICKS: i64 = crate::transport::Transport::PPQ / 16;

/// One track's follow stage: which pitch each held key is sounding, and
/// how many keys sound each pitch.
///
/// Two keys can land on one pitch — D and E both become E under a C chord
/// — and the pitch sounds once: one on when the first key goes down, one
/// off when the last comes up. An instrument never sees an on it is not
/// later given the off for.
#[derive(Clone)]
pub struct Follower {
    /// Per key: the pitch it is sounding, or [`SILENT`].
    sounding: [u8; 128],
    /// Per pitch: how many held keys are sounding it.
    refs: [u8; 128],
    /// How many keys are in the book.
    held: u16,
}

impl Default for Follower {
    fn default() -> Self {
        Self::new()
    }
}

impl Follower {
    #[must_use]
    pub const fn new() -> Self {
        Self { sounding: [SILENT; 128], refs: [0; 128], held: 0 }
    }

    /// Whether no key is held through this stage. With the mode off and
    /// nothing held, the stage has nothing to do and the mixer skips it.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.held == 0
    }

    /// Transform one block. `input` is the track's sorted event list;
    /// `tick_of` turns an event's sample offset into the song tick it plays
    /// at, which picks the chord. Everything comes out in `out`, which
    /// arrives empty and with capacity; an event past it is dropped rather
    /// than grown for, as everywhere in the MIDI layer.
    pub fn process(
        &mut self,
        mode: Follow,
        map: &ChordMap,
        input: &[MidiEvent],
        tick_of: impl Fn(u32) -> i64,
        out: &mut Vec<MidiEvent>,
    ) {
        let mut i = 0;
        while i < input.len() {
            let ev = input[i];
            if is_on(&ev) {
                // Voicing hears a struck chord as one: the ons that follow
                // within a sixty-fourth, together.
                let first = tick_of(ev.sample_offset);
                let mut end = i + 1;
                if mode == Follow::Voicing {
                    while end < input.len()
                        && end - i < MAX_GROUP
                        && is_on(&input[end])
                        && tick_of(input[end].sample_offset) - first <= GROUP_TICKS
                    {
                        end += 1;
                    }
                }
                // Scale follow asks for the scale — the chord's, or the
                // song key's where there is no chord; the others for the
                // chord. One binary search either way.
                let (chord, scale) = match mode {
                    Follow::Scale => (None, map.scale_at(first)),
                    _ => (map.at(first), 0),
                };
                self.strike(mode, chord, scale, &input[i..end], out);
                i = end;
                continue;
            }
            if is_off(&ev) {
                self.release(ev, out);
            } else {
                push(out, ev);
            }
            i += 1;
        }
    }

    /// Offs for every pitch this stage is sounding, and the book emptied —
    /// the transport stopped under held clip notes.
    pub fn flush(&mut self, out: &mut Vec<MidiEvent>) {
        for pitch in 0..128u8 {
            if self.refs[usize::from(pitch)] > 0 {
                push(out, MidiEvent { sample_offset: 0, status: 0x80, data1: pitch, data2: 0 });
            }
        }
        self.reset();
    }

    /// Forget everything silently: the panic path, where the instruments are
    /// being silenced anyway.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// A group of ons struck together: each key's pitch worked out, then
    /// sounded. `scale` is the pitch-class mask scale follow snaps to.
    fn strike(&mut self, mode: Follow, chord: Option<&ChordTones>, scale: u16, group: &[MidiEvent], out: &mut Vec<MidiEvent>) {
        // A key struck again without being released gives up its old pitch
        // first, so the book never holds one key twice.
        for ev in group {
            if self.sounding[usize::from(ev.data1 & 0x7F)] != SILENT {
                self.release(MidiEvent { status: 0x80 | (ev.status & 0x0F), data2: 0, ..*ev }, out);
            }
        }
        let mut targets = [0u8; MAX_GROUP];
        // A lone note with nothing held follows as in chords; anything that
        // joins a held voicing, or is struck with others, is voiced.
        let voiced = match chord {
            Some(chord) if mode == Follow::Voicing && (group.len() > 1 || self.held > 0) => {
                self.voice(group, chord, &mut targets);
                true
            }
            _ => false,
        };
        for (k, ev) in group.iter().enumerate() {
            let key = ev.data1 & 0x7F;
            // The same key twice in one group: the first gives its pitch
            // back before the second takes one, or it would never close.
            if self.sounding[usize::from(key)] != SILENT {
                self.release(MidiEvent { status: 0x80 | (ev.status & 0x0F), data2: 0, ..*ev }, out);
            }
            let pitch = match (voiced, chord, mode) {
                (true, _, _) => targets[k],
                // An empty mask leaves the note alone.
                (false, _, Follow::Scale) => nearest_in(key, scale),
                (false, Some(chord), Follow::Chords | Follow::Voicing) => nearest_in(key, chord.tones),
                _ => key,
            };
            self.sounding[usize::from(key)] = pitch;
            self.held += 1;
            let refs = &mut self.refs[usize::from(pitch)];
            *refs = refs.saturating_add(1);
            if *refs == 1 {
                push(out, MidiEvent { data1: pitch, ..*ev });
            }
        }
    }

    /// A key's off: the pitch its on opened closes, once no other held key
    /// is sounding it. A key the book never saw passes through untouched.
    fn release(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = usize::from(ev.data1 & 0x7F);
        let pitch = self.sounding[key];
        if pitch == SILENT {
            push(out, ev);
            return;
        }
        self.sounding[key] = SILENT;
        self.held = self.held.saturating_sub(1);
        let refs = &mut self.refs[usize::from(pitch)];
        *refs = refs.saturating_sub(1);
        if *refs == 0 {
            push(out, MidiEvent { data1: pitch, ..ev });
        }
    }
}

impl Follower {
    /// Re-voice a struck group onto `chord`, joining whatever this stage is
    /// already sounding: a key below every held key takes the bass; each key
    /// above takes the nearest chord tone above the voice under it, a tone
    /// nothing is sounding before a doubled one. `targets` gets one pitch per
    /// event, in the group's own order.
    fn voice(&self, group: &[MidiEvent], chord: &ChordTones, targets: &mut [u8; MAX_GROUP]) {
        // Ascending order of key, as indices into the group, without a sort
        // that might allocate: insertion over at most sixteen.
        let mut order = [0usize; MAX_GROUP];
        for (k, slot) in order.iter_mut().enumerate().take(group.len()) {
            *slot = k;
        }
        let order = &mut order[..group.len()];
        for i in 1..order.len() {
            let mut j = i;
            while j > 0 && group[order[j - 1]].data1 > group[order[j]].data1 {
                order.swap(j - 1, j);
                j -= 1;
            }
        }
        // What is held: the lowest key, and the pitch classes sounding — so a
        // note added to a held chord lands on a tone it does not have yet.
        // Two fixed walks of the 128-entry book, once per struck group and
        // never per sample: bounded, allocation-free work on the audio
        // thread, and cheaper than keeping a second book in step.
        let lowest_held = (0..128u8).find(|&k| self.sounding[usize::from(k)] != SILENT);
        let mut used: u16 = 0;
        for pitch in 0..128u8 {
            if self.refs[usize::from(pitch)] > 0 {
                used |= 1 << (pitch % 12);
            }
        }
        let mut below: i16 = -1;
        if let Some(&first) = order.first() {
            // Voices start above the highest held pitch under the group.
            let key = group[first].data1 & 0x7F;
            for held in (0..key).rev() {
                let pitch = self.sounding[usize::from(held)];
                if pitch != SILENT {
                    below = below.max(i16::from(pitch));
                }
            }
        }
        for (rank, &k) in order.iter().enumerate() {
            let key = group[k].data1 & 0x7F;
            let pitch = if rank == 0 && lowest_held.is_none_or(|low| key < low) {
                nearest_in(key, 1 << chord.bass)
            } else {
                nearest_above(key, below, chord.tones & !used)
                    .or_else(|| nearest_above(key, below, chord.tones))
                    .unwrap_or_else(|| nearest_in(key, chord.tones))
            };
            targets[k] = pitch;
            below = i16::from(pitch);
            used |= 1 << (pitch % 12);
        }
    }
}

/// The nearest note to `key` above `below` whose pitch class is in `mask`;
/// a tie goes down. Within two octaves, or nothing.
fn nearest_above(key: u8, below: i16, mask: u16) -> Option<u8> {
    if mask & 0x0FFF == 0 {
        return None;
    }
    for d in 0..=24i16 {
        for candidate in [i16::from(key) - d, i16::from(key) + d] {
            if candidate > below && (0..=127).contains(&candidate) && mask & (1 << (candidate % 12)) != 0 {
                return Some(candidate as u8);
            }
        }
    }
    None
}

fn is_on(ev: &MidiEvent) -> bool {
    ev.status & 0xF0 == 0x90 && ev.data2 > 0
}

fn is_off(ev: &MidiEvent) -> bool {
    ev.status & 0xF0 == 0x80 || (ev.status & 0xF0 == 0x90 && ev.data2 == 0)
}

/// Push within capacity, never past it: the real-time rule.
fn push(out: &mut Vec<MidiEvent>, ev: MidiEvent) {
    if out.len() < out.capacity() {
        out.push(ev);
    }
}

#[cfg(test)]
mod tests;
