//! The note book every pitch-bending MIDI stage keeps: which pitch each
//! held key is sounding, and how many keys sound each pitch.
//!
//! A stage that moves a key onto another pitch owes the instrument an off
//! for that pitch, not for the key — and the chord may have changed by the
//! time the key comes up. The book remembers, per key, the pitch its on
//! opened, so each off closes exactly that pitch across any change, with
//! no allocation. Two keys can land on one pitch — D and E both become E
//! under a C chord — and the pitch sounds once: one on when the first key
//! goes down, one off when the last comes up. An instrument never sees an
//! on it is not later given the off for.

use phosphor_plugin::MidiEvent;

/// A key with no pitch in the book.
const SILENT: u8 = 0xFF;

#[derive(Clone)]
pub(super) struct NoteBook {
    /// Per key: the pitch it is sounding, or [`SILENT`].
    sounding: [u8; 128],
    /// Per pitch: how many held keys are sounding it.
    refs: [u8; 128],
    /// How many keys are in the book.
    held: u16,
}

impl NoteBook {
    pub(super) const fn new() -> Self {
        Self { sounding: [SILENT; 128], refs: [0; 128], held: 0 }
    }

    /// Whether no key is held through the book.
    pub(super) fn is_idle(&self) -> bool {
        self.held == 0
    }

    /// The pitch `key` is sounding, if it is held through the book.
    pub(super) fn pitch_of(&self, key: u8) -> Option<u8> {
        let pitch = self.sounding[usize::from(key & 0x7F)];
        (pitch != SILENT).then_some(pitch)
    }

    /// Whether any held key is sounding `pitch`.
    pub(super) fn sounds(&self, pitch: u8) -> bool {
        self.refs[usize::from(pitch & 0x7F)] > 0
    }

    /// The on `ev`'s key, sounding `pitch`. A key struck again without
    /// being released gives up its old pitch first, so the book never
    /// holds one key twice; the on goes out only if nothing else already
    /// sounds the pitch.
    pub(super) fn open(&mut self, ev: MidiEvent, pitch: u8, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        if self.pitch_of(key).is_some() {
            self.close(off_for(ev), out);
        }
        self.sounding[usize::from(key)] = pitch;
        self.held += 1;
        let refs = &mut self.refs[usize::from(pitch)];
        *refs = refs.saturating_add(1);
        if *refs == 1 {
            push(out, MidiEvent { data1: pitch, ..ev });
        }
    }

    /// A key's off: the pitch its on opened closes, once no other held key
    /// is sounding it. A key the book never saw passes through untouched.
    pub(super) fn close(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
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

    /// A key's pressure, onto the pitch the key is sounding: a note moved
    /// keeps its pressure. A key the book never saw passes through
    /// untouched, as its off does.
    pub(super) fn press(&self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let pitch = self.pitch_of(ev.data1).unwrap_or(ev.data1);
        push(out, MidiEvent { data1: pitch, ..ev });
    }

    /// Offs for every pitch the book is sounding, and the book emptied.
    pub(super) fn flush(&mut self, out: &mut Vec<MidiEvent>) {
        for pitch in 0..128u8 {
            if self.sounds(pitch) {
                push(out, MidiEvent { sample_offset: 0, status: 0x80, data1: pitch, data2: 0 });
            }
        }
        *self = Self::new();
    }
}

/// The off that releases `ev`'s key, on its channel and at its moment.
pub(super) fn off_for(ev: MidiEvent) -> MidiEvent {
    MidiEvent { status: 0x80 | (ev.status & 0x0F), data2: 0, ..ev }
}

pub(super) fn is_on(ev: &MidiEvent) -> bool {
    ev.status & 0xF0 == 0x90 && ev.data2 > 0
}

pub(super) fn is_off(ev: &MidiEvent) -> bool {
    ev.status & 0xF0 == 0x80 || (ev.status & 0xF0 == 0x90 && ev.data2 == 0)
}

/// A key's own pressure (polyphonic aftertouch).
pub(super) fn is_pressure(ev: &MidiEvent) -> bool {
    crate::clip::is_key_pressure(ev.status)
}

/// Push within capacity, never past it: the real-time rule.
pub(super) fn push(out: &mut Vec<MidiEvent>, ev: MidiEvent) {
    if out.len() < out.capacity() {
        out.push(ev);
    }
}
