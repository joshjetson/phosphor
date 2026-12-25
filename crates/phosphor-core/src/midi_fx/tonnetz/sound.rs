//! What the Tonnetz sounds: the chord in force in its colour, voiced from
//! the last, the bass under it, and the ons and offs that make the
//! instrument hear it.

use phosphor_plugin::MidiEvent;

use super::colour::Colour;
use super::lattice::Triad;
use super::voice::{self, lead_fitted, Voicing, MAX_TONES};
use super::{newest, push, Bass, Mode, Tonnetz, CEILING};

/// The most pads held whose pitch classes the chord takes — the four
/// lowest, as it always was.
const PAD_TONES: usize = 4;

impl Tonnetz {
    /// The colour the chord in force sounds in, before "in key" is worked
    /// out for it: the one it landed with, or the chord knob's — the
    /// voicing key's toggle over it.
    pub(super) fn colour_now(&self) -> Colour {
        self.colour.over(self.knob_colour, self.overlay.flip)
    }

    /// `chord`'s tones in the colour in force, thinned to the voices left
    /// beside the bass.
    pub(super) fn tones_of(&self, chord: Triad) -> ([u8; MAX_TONES], usize) {
        let (tones, n) = self.colour_now().tones(chord, self.start);
        voice::thinned(&tones[..n], MAX_TONES - usize::from(self.bass_sounds()))
    }

    /// The chord's tones: the walk's chord in its colour or, on the pads,
    /// the classes the pads hold — the triad in its colour when they are
    /// exactly one, otherwise each held class, the four lowest at most.
    pub(super) fn tones(&self) -> ([u8; MAX_TONES], usize) {
        if self.mode != Mode::Pads || self.set == 0 || self.set == self.walk.chord.mask() {
            return self.tones_of(self.walk.chord);
        }
        let mut tones = [0; MAX_TONES];
        let mut n = 0;
        for pc in (0..12u8).filter(|pc| self.set & 1 << pc != 0).take(PAD_TONES) {
            tones[n] = pc;
            n += 1;
        }
        (tones, n)
    }

    /// The chord's root, for the bass: the walk's chord while it sounds
    /// whole; on the pads otherwise, the lowest pad down.
    pub(super) fn root(&self) -> u8 {
        let pads = self.held & !self.bass_keys;
        if self.mode == Mode::Pads && self.set != 0 && self.walk.chord.mask() & !self.set != 0 && pads != 0 {
            return self.pad_pc[pads.trailing_zeros() as usize];
        }
        self.walk.chord.root
    }

    /// Whether a bass note sounds under the chord, taking a voice of its
    /// own: a bass key's, or the knob's.
    fn bass_sounds(&self) -> bool {
        self.bass_keys != 0 || self.bass_now() != Bass::Off
    }

    /// Whether the bass plays the chord's root, so a big chord may leave
    /// the root to it.
    fn root_in_bass(&self) -> bool {
        match self.bass_key() {
            Some(key) => key % 12 == self.root(),
            None => self.bass_now() == Bass::Root,
        }
    }

    /// The voicing worked out again for the chord in force, from the one
    /// before, and the bass under it.
    pub(super) fn revoice_silently(&mut self) {
        let (tones, n) = self.tones();
        let (low, high) = self.range();
        let next = lead_fitted(&self.voicing, &tones[..n], self.spread_now(), low, high, self.root_in_bass());
        // The range never passes C8, but a chord too wide for a narrow one
        // can spill over its top: what spills goes under C8.
        self.settle(next.under(CEILING));
    }

    /// `next` is the voicing now: the bass worked out under it, and what
    /// moved noted for the panel.
    pub(super) fn settle(&mut self, next: Voicing) {
        self.bass_note = self.bass_for(&next);
        self.moved = next.keys() & !self.voicing.keys();
        self.voicing = next;
    }

    /// The bass note under `voicing`: a bass key's while one is down,
    /// otherwise the knob's (or the voicing keys').
    pub(super) fn bass_for(&self, voicing: &Voicing) -> Option<u8> {
        if let Some(key) = self.bass_key() {
            return self.bass_under(key % 12);
        }
        match self.bass_now() {
            Bass::Off => None,
            Bass::Lowest => voicing.lowest().and_then(|n| n.checked_sub(12)).filter(|&b| b >= self.bass_floor()),
            Bass::Root => self.bass_under(self.root()),
        }
    }

    /// The bass key heard: the newest of those down.
    fn bass_key(&self) -> Option<u8> {
        newest(self.bass_keys, |k| self.bass_at[usize::from(k)])
    }

    /// Pitch class `pc` under the range: of its pitches from a fifth under
    /// the octave below the range up to the range, the one nearest the
    /// last bass, or the octave just under the range when there is none —
    /// none at all under the floor (see `bass_floor`).
    fn bass_under(&self, pc: u8) -> Option<u8> {
        let low = i32::from(self.range().0);
        let aim = self.bass_note.map_or(low - 6, i32::from);
        (low - 17..low)
            .filter(|p| *p >= i32::from(self.bass_floor()) && p.rem_euclid(12) == i32::from(pc))
            .min_by_key(|p| ((p - aim).abs(), *p))
            .map(|p| p as u8)
    }

    /// The chord as voiced, sounding or resting: its voicing and its bass —
    /// on a stacked grid, every held key's chord at once.
    pub(super) fn voiced(&self) -> u128 {
        if self.stacking() {
            return self.fingers.book.union();
        }
        self.voicing.keys() | self.bass_note.map_or(0, |b| 1u128 << b)
    }

    /// The notes the device sounds: the chord while it is live, or a bass
    /// key's note alone while one is down.
    fn target(&self) -> u128 {
        if self.chord_live {
            // Less what a lone zone key holds back while a second may yet
            // name the chord (see `press_zone`).
            self.voiced() & !super::keys_of(self.held_back)
        } else if self.bass_keys != 0 {
            self.bass_note.map_or(0, |b| 1u128 << b)
        } else {
            0
        }
    }

    /// Make the instrument hear [`Self::target`]: offs for what leaves,
    /// then ons for what arrives.
    pub(super) fn sound(&mut self, offset: u32, again: bool, out: &mut Vec<MidiEvent>) {
        let target = self.target();
        let (offs, ons) = if again { (self.sounding, target) } else { (self.sounding & !target, target & !self.sounding) };
        emit(offs, MidiEvent { sample_offset: offset, status: 0x80, data1: 0, data2: 0 }, out);
        emit(ons, MidiEvent { sample_offset: offset, status: 0x90, data1: 0, data2: self.velocity.max(1) }, out);
        self.sounding = target;
    }

    /// Offs for everything sounding; the chord, the pads and the grid's
    /// stack let go.
    pub(super) fn silence(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        emit(self.sounding, MidiEvent { sample_offset: offset, status: 0x80, data1: 0, data2: 0 }, out);
        self.sounding = 0;
        self.chord_live = false;
        self.set = 0;
        self.fingers.book.clear();
        self.hold_nothing_back();
    }

    /// Nothing held back any more: every tone of the chord sounds.
    pub(super) fn hold_nothing_back(&mut self) {
        self.held_back = 0;
        self.deadline = None;
    }

    /// The catch a lone zone key opened ran out before sample `before`:
    /// what it held back sounds, at the sample it ran out — wherever the
    /// block edges fall.
    pub(super) fn third_due(&mut self, before: u64, out: &mut Vec<MidiEvent>) {
        if let Some(at) = self.deadline.filter(|&at| at < before) {
            self.hold_nothing_back();
            self.sound(u32::try_from(at.saturating_sub(self.clock)).unwrap_or(0), false, out);
        }
    }

    /// Everything stopped and every key forgotten: the offs the keys send
    /// later pass through, closing nothing.
    pub(super) fn let_go(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        self.silence(offset, out);
        self.held = 0;
        self.zone = 0;
        self.bass_keys = 0;
        self.swallow = 0;
    }
}

/// One event per key of `set`, lowest first, each `template` on that key.
fn emit(mut set: u128, template: MidiEvent, out: &mut Vec<MidiEvent>) {
    while set != 0 {
        let note = set.trailing_zeros() as u8;
        set &= set - 1;
        push(out, MidiEvent { data1: note, ..template });
    }
}
