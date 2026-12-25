//! The walk: twelve keys, twelve moves, and the path they leave.
//!
//! Every octave at or above the split plays the same map. Three keys flip
//! the chord across an edge of its triangle — P, L and R, each its own
//! undo — and every other key slides the chord along the lattice keeping
//! its quality, so a slide goes the same way from a major chord and from a
//! minor one. Read from C major, the key names where you land: E is Em, A
//! is Am, F is F, G is G, E♭ is E♭, A♭ is A♭, C♯ is C♯m. C strikes the
//! chord again where it is and D flips it, major to minor. The black keys
//! pair as mirrors, the lower of each pair going the flat way: E♭ and F♯ a
//! minor third up and down, A♭ and B♭ a major third down and up. B is N,
//! the minor iv of a major key and the major V of a minor one.

use super::lattice::Triad;

/// One key's move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// The same chord, struck again.
    Stay,
    /// The third kept, root and fifth moved a semitone: C to C♯m.
    Slide,
    P,
    L,
    R,
    /// R then L then P: C to Fm, Am to E.
    N,
    /// The same quality, `n` semitones up.
    Up(u8),
    /// The other quality, the root `n` semitones up from a major chord and
    /// `n` down from a minor one — the mirror P, L, R, S and N are cases
    /// of, so every flip undoes itself.
    Flip(u8),
    /// A set chord counted from this one's root: `n` semitones up, minor
    /// or major whatever this one is — the V7, the borrowed iv.
    Fixed(u8, bool),
    /// One step round the octatonic cycle: R from a major chord, P from a
    /// minor one, so the same key again and again goes round all eight.
    Octatonic,
    /// One step round the hexatonic cycle: L from a major chord, P from a
    /// minor one — six chords round.
    Hexatonic,
}

/// The move each pitch class plays, C first.
pub const WALK_KEYS: [Move; 12] = [
    Move::Stay,
    Move::Slide,
    Move::P,
    Move::Up(3),
    Move::L,
    Move::Up(5),
    Move::Up(9),
    Move::Up(7),
    Move::Up(8),
    Move::R,
    Move::Up(4),
    Move::N,
];

impl Move {
    /// The move a key plays.
    #[must_use]
    pub const fn of_key(key: u8) -> Move {
        WALK_KEYS[(key % 12) as usize]
    }

    /// Where it takes `from`.
    #[must_use]
    pub const fn apply(self, from: Triad) -> Triad {
        match self {
            Self::Stay => from,
            Self::Slide => {
                if from.minor {
                    Triad::new(from.root + 11, false)
                } else {
                    Triad::new(from.root + 1, true)
                }
            }
            Self::P => from.p(),
            Self::L => from.l(),
            Self::R => from.r(),
            Self::N => from.r().l().p(),
            Self::Up(n) => from.transposed(n),
            Self::Flip(n) => {
                if from.minor {
                    Triad::new(from.root + 12 - n % 12, false)
                } else {
                    Triad::new(from.root + n % 12, true)
                }
            }
            Self::Fixed(n, minor) => Triad::new(from.root + n % 12, minor),
            Self::Octatonic => {
                if from.minor { from.p() } else { from.r() }
            }
            Self::Hexatonic => {
                if from.minor { from.p() } else { from.l() }
            }
        }
    }

    /// Its tag on the lattice and the key map, two or three cells: the
    /// letter of a flip, the interval and its way for a slide.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Stay => "\u{00b7}",
            Self::Slide => "S",
            Self::P => "P",
            Self::L => "L",
            Self::R => "R",
            Self::N => "N",
            Self::Up(3) => "m3\u{2191}",
            Self::Up(9) => "m3\u{2193}",
            Self::Up(4) => "M3\u{2191}",
            Self::Up(8) => "M3\u{2193}",
            Self::Up(5) => "5\u{2193}",
            Self::Up(7) => "5\u{2191}",
            // The other layers' moves carry their own tags (see
            // `layers`).
            Self::Up(_) | Self::Flip(_) | Self::Fixed(..) | Self::Octatonic | Self::Hexatonic => "\u{00b7}",
        }
    }

    /// What the status line calls it: the move's letter, or the slide in
    /// words.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Stay => "again",
            Self::Slide => "S",
            Self::P => "P",
            Self::L => "L",
            Self::R => "R",
            Self::N => "N",
            Self::Up(3) => "up a minor 3rd",
            Self::Up(9) => "down a minor 3rd",
            Self::Up(4) => "up a major 3rd",
            Self::Up(8) => "down a major 3rd",
            Self::Up(5) => "down a 5th",
            Self::Up(7) => "up a 5th",
            Self::Up(_) | Self::Flip(_) | Self::Fixed(..) | Self::Octatonic | Self::Hexatonic => "moved",
        }
    }
}

/// The first key of the octave whose move takes `from` to `to`, if one
/// does — Stay only when they are the same chord.
#[must_use]
pub fn key_between(from: Triad, to: Triad) -> Option<u8> {
    (0..12u8).find(|&k| Move::of_key(k).apply(from) == to)
}

/// The most chords the trail remembers.
pub const MAX_TRAIL: usize = 8;

/// Where the walk is and where it has been: the chord in force and the
/// chords before it, newest first. A ring of fixed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walk {
    pub chord: Triad,
    trail: [Triad; MAX_TRAIL],
    len: u8,
}

impl Walk {
    #[must_use]
    pub const fn at(chord: Triad) -> Self {
        Self { chord, trail: [Triad::C; MAX_TRAIL], len: 0 }
    }

    /// The chords walked before this one, newest first.
    #[must_use]
    pub fn trail(&self) -> &[Triad] {
        &self.trail[..usize::from(self.len)]
    }

    /// Step to `to`, answering whether that was a step: striking the same
    /// chord again leaves the trail alone.
    pub fn go(&mut self, to: Triad) -> bool {
        if to == self.chord {
            return false;
        }
        self.trail.copy_within(0..MAX_TRAIL - 1, 1);
        self.trail[0] = self.chord;
        self.len = (self.len + 1).min(MAX_TRAIL as u8);
        self.chord = to;
        true
    }

    /// Make the last step land on `to` instead: a chord still landing key
    /// by key names itself once, not once a key. Landing back on the chord
    /// before takes the step back; answers whether a step is still there.
    /// Only for a walk whose last change was a step.
    pub fn amend(&mut self, to: Triad) -> bool {
        if self.len > 0 && self.trail[0] == to {
            return !self.back();
        }
        self.chord = to;
        true
    }

    /// Step back to the chord before, taking it off the trail; answers
    /// whether there was one.
    pub fn back(&mut self) -> bool {
        if self.len == 0 {
            return false;
        }
        self.chord = self.trail[0];
        self.trail.copy_within(1..MAX_TRAIL, 0);
        self.len -= 1;
        true
    }

    /// The walk packed in a word for the panel: the chord, counted from one
    /// so that zero is "no walk", whether it is sounding, and the trail.
    #[must_use]
    pub fn to_bits(&self, sounding: bool) -> u64 {
        let mut bits = u64::from(self.chord.index() + 1) | u64::from(sounding) << 5 | u64::from(self.len) << 6;
        for (i, t) in self.trail().iter().enumerate() {
            bits |= u64::from(t.index()) << (10 + 5 * i);
        }
        bits
    }

    /// The walk a word holds and whether it is sounding, or `None` for zero.
    #[must_use]
    pub fn from_bits(bits: u64) -> Option<(Self, bool)> {
        let chord = (bits & 0x1F) as u8;
        if chord == 0 {
            return None;
        }
        let index = |shift: u32| Triad::from_index(((bits >> shift) & 0x1F) as u8 % 24);
        let mut walk = Self::at(Triad::from_index((chord - 1) % 24));
        walk.len = (((bits >> 6) & 0xF) as u8).min(MAX_TRAIL as u8);
        for i in 0..usize::from(walk.len) {
            walk.trail[i] = index(10 + 5 * i as u32);
        }
        Some((walk, bits & 1 << 5 != 0))
    }
}

const _: () = assert!(10 + 5 * MAX_TRAIL <= 64, "the trail outgrew the panel word");
