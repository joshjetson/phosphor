//! The Tonnetz's hands: what each key does when it goes down and comes up,
//! in each mode — a move, the start zone, a bass key, a voicing key, a
//! pad — and the controllers it takes. The grid's keys are its own (see
//! [`super::grid`]).

use phosphor_plugin::MidiEvent;

use super::colour::Colour;
use super::layers::{Action, Layer, Voice};
use super::pads::{self, pad_pitch, ARROW_CCS};
use super::voice::Spread;
use super::walk::Move;
use super::{push, Mode, Tonnetz, MAX_OCTAVES};
use crate::midi_fx::tonnetz::lattice::Triad;

/// The keys under `split` that name `triad` in the zone: its root in the
/// octave just below the split, and for a minor chord the minor third
/// above it — the root taken an octave lower when the third would reach
/// the split. What a click on the lattice plays in the simple layout.
#[must_use]
pub fn zone_keys(triad: Triad, split: u8) -> (u8, Option<u8>) {
    let split = split.clamp(24, 96);
    let mut root = split - 1 - (split - 1 + 12 - triad.root) % 12;
    if triad.minor && root + 3 >= split {
        root -= 12;
    }
    (root, triad.minor.then_some(root + 3))
}

/// The keys of the layers' start zone that name `triad`: its three notes,
/// each in the zone's octave, so a chord whose third would leave the
/// octave is named in inversion, never with a key in the bass layer below.
#[must_use]
pub fn layer_zone_keys(triad: Triad) -> [u8; 3] {
    triad.tones().map(|pc| Layer::Start.octave() + pc)
}

impl Tonnetz {
    /// The layer of moves a key struck is on, for the panel. The bass,
    /// start and voicing keys leave it be: the moves they sit beside are
    /// still the ones the lattice should label.
    pub(super) fn note_seen(&mut self, key: u8) {
        let layer = Layer::of_key(key);
        if self.mode == Mode::Layers && layer.moves() {
            self.layer = layer;
        }
    }

    /// What a key does, by the mode.
    fn action(&self, key: u8) -> Option<Action> {
        match self.mode {
            Mode::Simple => Some(Action::Go(Move::of_key(key), Colour::Plain)),
            Mode::Layers => Some(Layer::of_key(key).key(key).action),
            Mode::Pads | Mode::Grid => None,
        }
    }

    /// One note-on outside the zone.
    pub(super) fn press(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        self.note_seen(key);
        if self.mode == Mode::Grid {
            return self.press_grid(ev, out);
        }
        if self.mode == Mode::Pads {
            return match self.grid.pad_of(key, self.first) {
                Some(pad) => self.press_pad(ev, pad, out),
                // Not a pad: the note plays as itself.
                None => push(out, ev),
            };
        }
        match self.action(key) {
            Some(Action::Go(mv, colour)) => self.press_move(ev, mv, colour, out),
            Some(Action::Home) => self.press_home(ev, out),
            Some(Action::Bass) => self.press_bass(ev, out),
            Some(Action::Voice(v)) => self.press_voice(ev, v, out),
            // The zone's keys are taken before here; nothing else is left.
            Some(Action::Start) | None => push(out, ev),
        }
    }

    /// The chord taken to `to` at the key's moment, landing with `colour`:
    /// voice-led, shared notes tied, or all struck again when `again`.
    /// Answers whether the walk took a step.
    fn land(&mut self, ev: MidiEvent, to: Triad, colour: Colour, again: bool, out: &mut Vec<MidiEvent>) -> bool {
        self.last_move = None;
        let stepped = self.walk.go(to);
        self.strike(ev, colour, again, out);
        stepped
    }

    /// The chord in force sounded at the key's moment, the key held for it.
    fn strike(&mut self, ev: MidiEvent, colour: Colour, again: bool, out: &mut Vec<MidiEvent>) {
        self.hold_nothing_back();
        self.sound_struck(ev, colour, again, out);
    }

    /// [`Self::strike`], keeping whatever a lone zone key holds back.
    fn sound_struck(&mut self, ev: MidiEvent, colour: Colour, again: bool, out: &mut Vec<MidiEvent>) {
        self.held |= 1 << (ev.data1 & 0x7F);
        self.zone_at = None;
        self.colour = colour;
        self.chord_live = true;
        self.revoice_silently();
        self.velocity = ev.data2;
        self.sound(ev.sample_offset, again, out);
    }

    /// A move key's on: one step, in the move's colour — or, on stay, the
    /// key that made the last move struck again where it took you. The
    /// cycles' keys always go on round: going round is what they are for.
    fn press_move(&mut self, ev: MidiEvent, mv: Move, colour: Colour, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        let layer = if self.mode == Mode::Simple { Layer::Single } else { Layer::of_key(key) };
        let this = (!matches!(mv, Move::Octatonic | Move::Hexatonic)).then_some((layer, key % 12));
        if self.repeat == super::Repeat::Stay && this.is_some() && self.last_move == this {
            return self.strike(ev, colour, true, out);
        }
        let to = super::layers::landing(mv, colour, self.walk.chord);
        self.land(ev, to, colour, mv == Move::Stay, out);
        self.last_move = this;
    }

    /// The keys that would strike the chord in force again rather than
    /// move it, for the panel: on stay, the last move's key — in the
    /// simple layout, in every octave above the split.
    pub(super) fn again_keys(&self) -> u128 {
        let Some((layer, pc)) = self.last_move.filter(|_| self.repeat == super::Repeat::Stay) else { return 0 };
        match self.mode {
            Mode::Simple => super::PC_KEYS[usize::from(pc)] & !((1u128 << self.split) - 1),
            Mode::Layers => 1 << (layer.octave() + pc),
            Mode::Pads | Mode::Grid => 0,
        }
    }

    /// Home: the start chord, the voicing keys' changes cleared, voice-led
    /// from where the hand is.
    fn press_home(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        self.overlay = super::Overlay::default();
        self.land(ev, self.start, Colour::Plain, false, out);
    }

    /// Zone keys struck together — `keys`, landing at `ev`'s moment — name
    /// one chord. A new key landing within the catch of the zone's last
    /// chord, while a key of it is still down, amends that chord rather
    /// than stepping again, so a triad rolled over a few milliseconds is
    /// one step on the trail, led from the notes already sounding. A key
    /// of that chord struck again is a press of its own, however soon.
    ///
    /// A lone key names a major chord that a second key, a minor third up,
    /// would make minor: so it sounds the root and fifth at once and holds
    /// the third back until the catch runs out (see `third_due`). A second
    /// key in time supplies its own third; none, and the major third comes
    /// at the catch's last sample. No note outside the chord ever sounds,
    /// and only a lone key's third is ever late.
    pub(super) fn press_zone(&mut self, ev: MidiEvent, keys: u128, out: &mut Vec<MidiEvent>) {
        let now = self.clock + u64::from(ev.sample_offset);
        let soon = self.zone_at.is_some_and(|at| now.saturating_sub(at) <= self.catch);
        let amend = soon && self.zone != 0 && keys & self.caught == 0;
        self.caught = if amend { self.caught | keys } else { keys };
        self.held |= keys;
        self.zone |= keys;
        let to = self.zone_chord();
        self.colour = Colour::Plain;
        if amend {
            // The first key named a new chord: that step lands here instead.
            // It named the chord already in force: this is the step.
            self.zone_stepped = if self.zone_stepped { self.walk.amend(to) } else { self.walk.go(to) };
            // Led from what is sounding — the root and fifth alone, while
            // the third is held back — so the notes already struck stay
            // put and only the new ones arrive.
            self.voicing = self.voicing.keep(!self.held_back);
            let deadline = self.deadline.unwrap_or(now);
            self.hold_back_if_lone(deadline);
            self.revoice_silently();
            self.velocity = ev.data2;
            self.sound(ev.sample_offset, false, out);
        } else {
            self.last_move = None;
            self.zone_stepped = self.walk.go(to);
            self.hold_back_if_lone(now + self.catch);
            self.sound_struck(ev, Colour::Plain, false, out);
            self.zone_at = Some(now);
        }
    }

    /// With the zone's keys all one pitch class — a lone key, the chord's
    /// quality still open — hold back the tones the major and minor chords
    /// on that root do not share, in the chord knob's colour, until
    /// `deadline`; otherwise hold nothing back.
    fn hold_back_if_lone(&mut self, deadline: u64) {
        let pcs = self.zone_pcs();
        if pcs.count_ones() != 1 {
            return self.hold_nothing_back();
        }
        let root = pcs.trailing_zeros() as u8;
        let set = |t: Triad| {
            let (tones, n) = self.tones_of(t);
            tones[..n].iter().fold(0u16, |m, &pc| m | 1 << pc)
        };
        self.held_back = set(Triad::new(root, false)) & !set(Triad::new(root, true));
        self.deadline = (self.held_back != 0).then_some(deadline);
    }

    /// A bass key: its note under the chord while it is down — alone, if
    /// no chord is sounding, the way a left hand plays.
    fn press_bass(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        self.held |= 1 << key;
        // Every bass key down is kept, the newest heard.
        self.bass_keys |= 1 << key;
        self.bass_count = self.bass_count.wrapping_add(1);
        if let Some(at) = self.bass_at.get_mut(usize::from(key)) {
            *at = self.bass_count;
        }
        let v = self.voicing;
        self.bass_note = self.bass_for(&v);
        self.velocity = ev.data2;
        self.sound(ev.sample_offset, false, out);
    }

    /// A voicing key: the change made now, under whatever is sounding.
    /// Back and again play a chord, as a move does; the rest change the
    /// voicing and are done, their offs eaten.
    fn press_voice(&mut self, ev: MidiEvent, v: Voice, out: &mut Vec<MidiEvent>) {
        match v {
            Voice::Back => {
                // The chord before, taken off the trail rather than added
                // to it, so pressing back again goes further back — on
                // stay too, since going back is its job.
                self.walk.back();
                self.last_move = None;
                self.strike(ev, Colour::Plain, false, out);
                return;
            }
            Voice::Again => {
                self.strike(ev, self.colour, true, out);
                return;
            }
            Voice::Release => {
                self.let_go(ev.sample_offset, out);
                self.swallow |= 1 << (ev.data1 & 0x7F);
                return;
            }
            _ => {}
        }
        self.swallow |= 1 << (ev.data1 & 0x7F);
        let octaves = self.overlay.octaves;
        match v {
            Voice::OctaveDown => self.overlay.octaves = (octaves - 1).max(-MAX_OCTAVES),
            Voice::OctaveUp => self.overlay.octaves = (octaves + 1).min(MAX_OCTAVES),
            Voice::Closer => self.overlay.spread = Some(Spread::Close),
            Voice::Wider => self.overlay.spread = Some(Spread::Open),
            Voice::BassStep => self.overlay.bass = Some(self.bass_now().next()),
            Voice::Colour => self.overlay.flip = !self.overlay.flip,
            Voice::Latch => {
                self.overlay.latch = Some(!self.latched());
                self.release_if_lifted(ev.sample_offset, out);
            }
            Voice::InversionUp | Voice::InversionDown => {
                // Never past the range: an inversion that would climb over
                // the high knob or under the low one is not taken.
                let next = self.voicing.inverted(v == Voice::InversionUp);
                let (low, high) = self.range();
                let inside = next.notes().iter().all(|&n| (low..=high).contains(&n));
                if inside {
                    self.settle(next);
                    self.resound(ev.sample_offset, out);
                }
                return;
            }
            Voice::Back | Voice::Again | Voice::Release => {}
        }
        if matches!(v, Voice::OctaveDown | Voice::OctaveUp) {
            // The hand goes with the range, so the voicing leads from an
            // octave away rather than folding back to where it was.
            let shift = if v == Voice::OctaveUp { 12 } else { -12 };
            self.voicing = self.voicing.shifted(shift);
        }
        self.revoice_silently();
        self.resound(ev.sample_offset, out);
    }

    /// Whatever is sounding, voiced as it is now, ties kept.
    fn resound(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        if self.sounding != 0 {
            self.sound(offset, false, out);
        }
    }

    /// A pad's on: its note joins the pads held — or, with every pad up,
    /// starts a new set, so a latched chord is replaced rather than added
    /// to — and the set is voiced from where the hand was. On stay, the
    /// first pad of a new set sounds in the octave from middle C whatever
    /// played before, so a pad struck alone is always the same note, and
    /// the pads added to it are led from there. A triad the pads complete
    /// is the chord: a step on the trail.
    fn press_pad(&mut self, ev: MidiEvent, pad: (u8, u8), out: &mut Vec<MidiEvent>) {
        let key = ev.data1 & 0x7F;
        let pc = pad_pitch(self.corner(), pad);
        self.pad_pc[usize::from(key)] = pc;
        let fresh = self.held & !self.bass_keys == 0;
        if fresh {
            self.set = 0;
        }
        self.held |= 1 << key;
        self.set |= 1 << pc;
        // The newest triangle is the chord: of the 24 triads, the first the
        // new pad completes — so a fourth pad turning C into Cmaj7 walks
        // on to the Em it also makes.
        if let Some(t) = (0..24u8).map(Triad::from_index).find(|t| t.mask() & !self.set == 0 && t.mask() & 1 << pc != 0) {
            self.walk.go(t);
        }
        self.colour = Colour::Plain;
        self.chord_live = true;
        if fresh && self.repeat == super::Repeat::Stay {
            // Led from the octave from middle C, not from the hand: every
            // note of it is new.
            self.voicing = super::voice::Voicing::of(&[super::FRESH_C + pc]);
            self.bass_note = None;
            self.revoice_silently();
            self.moved = self.voicing.keys();
        } else {
            self.revoice_silently();
        }
        self.velocity = ev.data2;
        self.sound(ev.sample_offset, false, out);
    }

    /// One note-off: a voicing key's eaten; a pad's note leaves the set,
    /// the other voices staying where they are; the chord stops with the
    /// last key up, unless latched; a bass key's note goes with it.
    pub(super) fn lift(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let bit = 1u128 << (ev.data1 & 0x7F);
        if self.swallow & bit != 0 {
            self.swallow &= !bit;
            return;
        }
        if self.held & bit == 0 {
            // A key the device never took — down before it was added, or a
            // note off the pads.
            push(out, ev);
            return;
        }
        if self.mode == Mode::Grid {
            return self.lift_grid(ev, out);
        }
        self.held &= !bit;
        self.zone &= !bit;
        self.bass_keys &= !bit;
        let chord_keys = self.held & !self.bass_keys;
        if chord_keys == 0 && !self.latched() {
            self.chord_live = false;
            self.set = 0;
        } else if self.mode == Mode::Pads && chord_keys != 0 {
            // The set is what is still held: a note let go leaves, and no
            // voice moves to fill its place.
            self.set = 0;
            let mut keys = chord_keys;
            while keys != 0 {
                self.set |= 1 << self.pad_pc[keys.trailing_zeros() as usize];
                keys &= keys - 1;
            }
            let (tones, n) = self.tones();
            let keep = tones[..n].iter().fold(0u16, |m, &pc| m | 1 << pc);
            let next = self.voicing.keep(keep);
            self.settle(next);
        }
        // A bass key let go hands the bass back to the knob.
        let v = self.voicing;
        self.bass_note = self.bass_for(&v);
        self.sound(ev.sample_offset, false, out);
    }

    /// Latch has come off: with no chord key down, what it kept goes.
    pub(super) fn release_if_lifted(&mut self, offset: u32, out: &mut Vec<MidiEvent>) {
        if !self.latched() && self.held & !self.bass_keys == 0 {
            self.chord_live = false;
            self.set = 0;
            if self.bass_keys == 0 {
                self.silence(offset, out);
            } else {
                self.sound(offset, false, out);
            }
        }
    }

    /// Anything not a note: a Launchpad's arrows scroll the grid — on any
    /// other controller those numbers are the reverb and chorus sends, and
    /// pass — aftertouch on a key the device took is dropped, since it
    /// would land on the wrong pitch, and everything else passes through.
    pub(super) fn other(&mut self, ev: MidiEvent, out: &mut Vec<MidiEvent>) {
        let kind = ev.status & 0xF0;
        let arrows = self.mode == Mode::Pads && self.grid == pads::Grid::Launchpad;
        if arrows && kind == 0xB0 && ARROW_CCS.contains(&ev.data1) {
            if ev.data2 > 0 {
                if let Some(corner) = pads::scrolled(self.corner(), ev.data1) {
                    self.scroll = (corner + 12 - self.start.root) % 12;
                }
            }
            return;
        }
        if kind == 0xA0 && self.held & 1 << (ev.data1 & 0x7F) != 0 {
            return;
        }
        push(out, ev);
    }
}
