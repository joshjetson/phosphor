//! The layers: the whole keyboard, one job an octave.
//!
//! Inside an octave the keys read left to right the way the single moves
//! do, so one octave learnt is the pattern of all of them; each octave is a
//! different layer of moves. The layout is fixed to note numbers, so a
//! clip means the same thing on any keyboard, and a short keyboard reaches
//! the rest with its own octave buttons:
//!
//! | keys      | layer                                         |
//! |-----------|-----------------------------------------------|
//! | A0 – B1   | a bass note under the chord                   |
//! | C2 – B2   | the start chord, named by the keys            |
//! | C3 – B3   | single moves — the walk's own map             |
//! | C4 – B4   | two-step moves: the twelve chords the single  |
//! |           | moves never reach, so the two cover all 24    |
//! | C5 – B5   | named moves, by the root from the chord: the  |
//! |           | tritone sub, V/V, the chromatic mediants, iv, |
//! |           | V7, the backdoor bVII7, and steps round the   |
//! |           | octatonic and hexatonic cycles                |
//! | C6 – B6   | the single moves again, landing with colour   |
//! | C7 – C8   | the voicing: octave, inversion, spread, …     |
//!
//! Every table here is data: a layer is twelve [`Key`]s, a key an
//! [`Action`] and the words the panel shows for it.

use super::lattice::Triad;
use super::walk::Move;

/// What a chord sounds with besides its triad. The voicing holds four
/// notes, so each is at most one more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Plain,
    /// maj7 on a major chord, m7 on a minor one: the lattice's own
    /// seventh, the triangle next door.
    Seventh,
    /// A dominant seventh, the third made major whatever the move left.
    Dom7,
    Add9,
    Sus2,
    Sus4,
}

impl Colour {
    pub const ALL: [Colour; 6] = [Self::Plain, Self::Seventh, Self::Dom7, Self::Add9, Self::Sus2, Self::Sus4];

    #[must_use]
    pub const fn index(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index {
            1 => Self::Seventh,
            2 => Self::Dom7,
            3 => Self::Add9,
            4 => Self::Sus2,
            5 => Self::Sus4,
            _ => Self::Plain,
        }
    }

    /// The chord's tones as pitch classes, root first, and how many.
    #[must_use]
    pub fn tones(self, t: Triad) -> ([u8; 4], usize) {
        let pc = |i: u8| (t.root + i) % 12;
        let [r, third, fifth] = t.tones();
        match self {
            Self::Plain => ([r, third, fifth, 0], 3),
            Self::Seventh => ([r, third, fifth, t.seventh()], 4),
            Self::Dom7 => ([r, pc(4), fifth, pc(10)], 4),
            Self::Add9 => ([r, third, fifth, pc(2)], 4),
            Self::Sus2 => ([r, pc(2), fifth, 0], 3),
            Self::Sus4 => ([r, pc(5), fifth, 0], 3),
        }
    }

    /// How the chord vocabulary writes it after the root.
    #[must_use]
    pub const fn suffix(self, minor: bool) -> &'static str {
        match (self, minor) {
            (Self::Plain, false) => "",
            (Self::Plain, true) => "m",
            (Self::Seventh, false) => "maj7",
            (Self::Seventh, true) => "m7",
            (Self::Dom7, _) => "7",
            (Self::Add9, false) => "add9",
            (Self::Add9, true) => "madd9",
            (Self::Sus2, _) => "sus2",
            (Self::Sus4, _) => "sus4",
        }
    }

    /// Its mark on the key map, after the move's tag.
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Seventh => "7",
            Self::Dom7 => "dom",
            Self::Add9 => "9",
            Self::Sus2 => "s2",
            Self::Sus4 => "s4",
        }
    }
}

/// A voicing key's job. Every one is play state over the knobs: never
/// saved, never an undo step, cleared when play starts and by home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    OctaveDown,
    InversionDown,
    OctaveUp,
    InversionUp,
    Closer,
    Wider,
    /// The bass knob's next setting: off, root, lowest.
    BassStep,
    Sevenths,
    Latch,
    /// The chord before, off the trail.
    Back,
    /// The chord struck again.
    Again,
    /// Everything sounding stopped.
    Release,
}

/// What one key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// A bass note under the chord, held while the key is.
    Bass,
    /// A key of the start zone: the keys held name a chord to jump to.
    Start,
    /// A move, landing with a colour.
    Go(Move, Colour),
    /// Back to the start chord, the voicing keys' changes cleared.
    Home,
    Voice(Voice),
}

/// A key of a layer: what it does, its tag on the lattice and the key map
/// (three or four cells), and the words the status line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub action: Action,
    pub tag: &'static str,
    pub words: &'static str,
}

/// Where a move in a colour takes `from`: the dominant's third is major
/// whatever the move left (Cm to G7), and what comes next is walked from
/// that.
#[must_use]
pub const fn landing(mv: Move, colour: Colour, from: Triad) -> Triad {
    let to = mv.apply(from);
    if matches!(colour, Colour::Dom7) { Triad::new(to.root, false) } else { to }
}

impl Key {
    /// Where the key takes the chord `from`, and in what colour; `None`
    /// for a key that moves no chord.
    #[must_use]
    pub const fn lands(self, from: Triad, home: Triad) -> Option<(Triad, Colour)> {
        match self.action {
            Action::Go(mv, colour) => Some((landing(mv, colour, from), colour)),
            Action::Home => Some((home, Colour::Plain)),
            _ => None,
        }
    }
}

/// The first key of `layer`'s octave that takes `from` to `to`, by pitch
/// class.
#[must_use]
pub fn key_to(layer: Layer, from: Triad, to: Triad, home: Triad) -> Option<u8> {
    (0..12u8).find(|&k| layer.key_at(k).lands(from, home).is_some_and(|(t, _)| t == to))
}

const fn go(mv: Move, colour: Colour, tag: &'static str, words: &'static str) -> Key {
    Key { action: Action::Go(mv, colour), tag, words }
}

/// A single move, in the walk's own words.
const fn single(mv: Move, colour: Colour) -> Key {
    go(mv, colour, mv.tag(), mv.words())
}

const fn voice(v: Voice, tag: &'static str, words: &'static str) -> Key {
    Key { action: Action::Voice(v), tag, words }
}

/// The layers, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Bass,
    Start,
    Single,
    TwoStep,
    Named,
    Colour,
    Voicing,
}

impl Layer {
    pub const ALL: [Layer; 7] =
        [Self::Bass, Self::Start, Self::Single, Self::TwoStep, Self::Named, Self::Colour, Self::Voicing];

    #[must_use]
    pub const fn index(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Bass,
            1 => Self::Start,
            3 => Self::TwoStep,
            4 => Self::Named,
            5 => Self::Colour,
            6 => Self::Voicing,
            _ => Self::Single,
        }
    }

    /// The layer a key is on. Everything under C2 is bass — an 88 starts
    /// at A0 — and everything from C7 up is the voicing.
    #[must_use]
    pub const fn of_key(key: u8) -> Self {
        match key / 12 {
            0..=2 => Self::Bass,
            3 => Self::Start,
            4 => Self::Single,
            5 => Self::TwoStep,
            6 => Self::Named,
            7 => Self::Colour,
            _ => Self::Voicing,
        }
    }

    /// Its first key and its last.
    #[must_use]
    pub const fn span(self) -> (u8, u8) {
        match self {
            Self::Bass => (21, 35),
            Self::Voicing => (96, 108),
            _ => (self.index() * 12 + 24, self.index() * 12 + 35),
        }
    }

    /// The C its octave starts on.
    #[must_use]
    pub const fn octave(self) -> u8 {
        let (first, _) = self.span();
        first - first % 12
    }

    /// What pitch class `pc` of its octave does.
    #[must_use]
    pub const fn key_at(self, pc: u8) -> Key {
        self.key(self.octave() + pc % 12)
    }

    /// Its name on the ribbon and in the status line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bass => "bass",
            Self::Start => "start",
            Self::Single => "moves",
            Self::TwoStep => "two-step",
            Self::Named => "named",
            Self::Colour => "colour",
            Self::Voicing => "voicing",
        }
    }

    /// What `key` does on this layer — the bass and start layers' keys
    /// all do one thing. The top C, C8, is the voicing's thirteenth key.
    #[must_use]
    pub const fn key(self, key: u8) -> Key {
        let pc = (key % 12) as usize;
        match self {
            Self::Bass => Key { action: Action::Bass, tag: "bass", words: "bass" },
            Self::Start => Key { action: Action::Start, tag: "", words: "start" },
            Self::Single => SINGLE[pc],
            Self::TwoStep => TWO_STEP[pc],
            Self::Named => NAMED[pc],
            Self::Colour => COLOUR[pc],
            Self::Voicing if key >= 108 => voice(Voice::Release, "off", "release all"),
            Self::Voicing => VOICING[pc],
        }
    }

    /// Whether its keys move the chord on the lattice, so the panel labels
    /// where each lands.
    #[must_use]
    pub const fn moves(self) -> bool {
        matches!(self, Self::Single | Self::TwoStep | Self::Named | Self::Colour)
    }
}

/// The walk's map: the same moves as the simple layout's every octave.
pub const SINGLE: [Key; 12] = {
    let mut keys = [single(Move::Stay, Colour::Plain); 12];
    let mut k = 0;
    while k < 12 {
        keys[k] = single(super::walk::WALK_KEYS[k], Colour::Plain);
        k += 1;
    }
    keys
};

/// The twelve chords the single moves never reach, so the two octaves
/// cover all 24 from any chord. The keys that move the root keep the
/// quality and move it by their own name (C# up a semitone, F# the
/// tritone); the rest flip the quality the mirrored way P, L and R do, so
/// each lands back where it came from when pressed again from there. Eb,
/// G and Ab land on their single key's chord in the other quality.
pub const TWO_STEP: [Key; 12] = [
    go(Move::Flip(6), Colour::Plain, "RPR", "the far flip"),
    go(Move::Up(1), Colour::Plain, "+1", "up a semitone"),
    go(Move::Up(2), Colour::Plain, "+2", "up a whole step"),
    go(Move::Flip(3), Colour::Plain, "PRP", "up a minor 3rd, flipped"),
    go(Move::Flip(11), Colour::Plain, "LRL", "L and a third on"),
    go(Move::Flip(10), Colour::Plain, "-2\u{2195}", "down a step, flipped"),
    go(Move::Up(6), Colour::Plain, "TT", "the tritone"),
    go(Move::Flip(7), Colour::Plain, "LRP", "up a 5th, flipped"),
    go(Move::Flip(8), Colour::Plain, "H", "the hexatonic pole"),
    go(Move::Flip(2), Colour::Plain, "RLR", "R and a third on"),
    go(Move::Up(10), Colour::Plain, "-2", "down a whole step"),
    go(Move::Up(11), Colour::Plain, "-1", "down a semitone"),
];

/// Named moves, each key the new root counted from the chord's: C# the
/// tritone sub (bII7), D the V of V, Eb E Ab A the chromatic mediants, F
/// the borrowed iv, G the V7, Bb the backdoor bVII7. C goes home; F# and
/// B step round the octatonic and hexatonic cycles, so pressing one again
/// and again goes all the way round.
pub const NAMED: [Key; 12] = [
    Key { action: Action::Home, tag: "home", words: "home" },
    go(Move::Fixed(1, false), Colour::Dom7, "sub", "the tritone sub"),
    go(Move::Fixed(2, false), Colour::Dom7, "V/V", "the V of V"),
    go(Move::Up(3), Colour::Plain, "bIII", "the mediant bIII"),
    go(Move::Up(4), Colour::Plain, "III", "the mediant III"),
    go(Move::Fixed(5, true), Colour::Plain, "iv", "the borrowed iv"),
    go(Move::Octatonic, Colour::Plain, "oct", "an octatonic step"),
    go(Move::Fixed(7, false), Colour::Dom7, "V7", "the V7"),
    go(Move::Up(8), Colour::Plain, "bVI", "the mediant bVI"),
    go(Move::Up(9), Colour::Plain, "VI", "the mediant VI"),
    go(Move::Fixed(10, false), Colour::Dom7, "bk7", "the backdoor bVII7"),
    go(Move::Hexatonic, Colour::Plain, "hex", "a hexatonic step"),
];

/// The single moves landing with colour. G is the dominant: from a minor
/// chord its third is made major (Cm to G7).
pub const COLOUR: [Key; 12] = {
    const COLOURS: [Colour; 12] = [
        Colour::Add9,
        Colour::Seventh,
        Colour::Add9,
        Colour::Seventh,
        Colour::Seventh,
        Colour::Seventh,
        Colour::Sus2,
        Colour::Dom7,
        Colour::Seventh,
        Colour::Seventh,
        Colour::Sus4,
        Colour::Add9,
    ];
    let mut keys = SINGLE;
    let mut k = 0;
    while k < 12 {
        keys[k] = single(super::walk::WALK_KEYS[k], COLOURS[k]);
        k += 1;
    }
    keys
};

/// The voicing keys, C7 to B7 (C8 releases everything): the white keys
/// down and up in pairs, octave then inversion, then closer and wider.
pub const VOICING: [Key; 12] = [
    voice(Voice::OctaveDown, "8va\u{2193}", "down an octave"),
    voice(Voice::InversionDown, "inv\u{2193}", "the inversion below"),
    voice(Voice::OctaveUp, "8va\u{2191}", "up an octave"),
    voice(Voice::InversionUp, "inv\u{2191}", "the inversion above"),
    voice(Voice::Closer, "close", "closer"),
    voice(Voice::Wider, "wide", "wider"),
    voice(Voice::BassStep, "bass", "the next bass"),
    voice(Voice::Sevenths, "7th", "sevenths on or off"),
    voice(Voice::Latch, "latch", "latch on or off"),
    voice(Voice::Back, "back", "the chord before"),
    voice(Voice::Again, "\u{00b7}", "again"),
    Key { action: Action::Home, tag: "home", words: "home" },
];

/// Panel words for the keys knob: the keyboard's size, for the ribbon to
/// show the keys it covers.
pub const SIZE_LABELS: [&str; 5] = ["25", "37", "49", "61", "88"];

/// The keys a keyboard of each size sends with its octave buttons at
/// rest: the lowest and the highest.
#[must_use]
pub const fn size_span(size: u8) -> (u8, u8) {
    match size {
        0 => (48, 72),
        1 => (48, 84),
        2 => (36, 84),
        3 => (36, 96),
        _ => (21, 108),
    }
}

/// The octave shift a keyboard of `size` is at after playing `key`, from
/// the shift it was at: the same while the key is within reach, the
/// nearest that reaches it otherwise.
#[must_use]
pub const fn page_for(size: u8, page: i8, key: u8) -> i8 {
    let (lo, hi) = size_span(size);
    let (lo, hi, key) = (lo as i16 + 12 * page as i16, hi as i16 + 12 * page as i16, key as i16);
    let moved = if key < lo {
        -((lo - key + 11) / 12)
    } else if key > hi {
        (key - hi + 11) / 12
    } else {
        0
    };
    let page = page as i16 + moved;
    (if page < -6 { -6 } else if page > 6 { 6 } else { page }) as i8
}
