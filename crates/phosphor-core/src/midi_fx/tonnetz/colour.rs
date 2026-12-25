//! What a chord sounds with besides its triad: the chord knob's settings,
//! and the colours the layers' keys land with — one list, so the knob, the
//! colour layer and the panel's names can never disagree about a chord.
//!
//! The walk only ever makes major and minor triads. A colour keeps the
//! triad's root and, where it can, its quality: a ninth on C is Cmaj9 and
//! on Am is Am9. The diminished and augmented colours, the dominant seventh
//! and the sus chords set the quality themselves, whatever the walk left.
//! "In key" gives each chord the seventh it has in the start chord's key:
//! a minor chord its m7, a major one a dominant 7 when the key holds its
//! flat seventh and a maj7 when it does not — so in C the walk plays Cmaj7
//! Dm7 Em7 Fmaj7 G7 Am7, the chords from outside become secondary
//! dominants (D7, E7, A7, B7) or borrowed major sevenths (Abmaj7, Ebmaj7),
//! and Db, the tritone substitute, is Db7.

use super::lattice::Triad;
use super::voice::MAX_TONES;
use crate::chord_vocab::{scale_mask, scales};

/// A colour. The first six are the ones the layers' keys land with — the
/// panel's word carries them in three bits (see [`super::Played`]).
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
    /// The seventh the start chord's key gives the chord.
    InKey,
    /// maj9 or m9.
    Ninth,
    /// m11 on a minor chord. On a major one the natural eleventh would
    /// rub against the third, so it is raised — maj9#11, the Lydian
    /// chord — and the fifth left out, as a pianist plays it.
    Eleventh,
    /// maj13 or m13, thinned the way it is played: root, third, seventh,
    /// ninth and thirteenth, the fifth and the eleventh left out.
    Thirteenth,
    Sixth,
    Dim,
    Dim7,
    /// m7♭5, the half-diminished seventh.
    HalfDim,
    Aug,
}

impl Colour {
    /// The chord knob's settings in its order. A session stores the
    /// position, so the order is fixed: the old 7ths knob's off and on are
    /// the first two, and a new colour only ever goes on the end.
    pub const KNOB: [Colour; 15] = [
        Self::Plain,
        Self::Seventh,
        Self::InKey,
        Self::Ninth,
        Self::Eleventh,
        Self::Thirteenth,
        Self::Sixth,
        Self::Add9,
        Self::Dom7,
        Self::Sus2,
        Self::Sus4,
        Self::Dim,
        Self::Dim7,
        Self::HalfDim,
        Self::Aug,
    ];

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
            6 => Self::InKey,
            7 => Self::Ninth,
            8 => Self::Eleventh,
            9 => Self::Thirteenth,
            10 => Self::Sixth,
            11 => Self::Dim,
            12 => Self::Dim7,
            13 => Self::HalfDim,
            14 => Self::Aug,
            _ => Self::Plain,
        }
    }

    /// The chord knob's setting at `position`; past the end, the triad.
    #[must_use]
    pub const fn from_knob(position: u8) -> Self {
        if (position as usize) < Self::KNOB.len() { Self::KNOB[position as usize] } else { Self::Plain }
    }

    /// Its position on the chord knob.
    #[must_use]
    pub fn knob(self) -> u8 {
        Self::KNOB.iter().position(|&c| c == self).unwrap_or(0) as u8
    }

    /// The chord knob's word for it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Plain => "triad",
            Self::Seventh => "7th",
            Self::Dom7 => "dom7",
            Self::Add9 => "add9",
            Self::Sus2 => "sus2",
            Self::Sus4 => "sus4",
            Self::InKey => "in key",
            Self::Ninth => "9th",
            Self::Eleventh => "11th",
            Self::Thirteenth => "13th",
            Self::Sixth => "6th",
            Self::Dim => "dim",
            Self::Dim7 => "dim7",
            Self::HalfDim => "\u{00f8}7",
            Self::Aug => "aug",
        }
    }

    /// The colour a chord sounds in, landed with `self`: a key's own colour
    /// wins, and a plain landing takes the knob's. `flip` is the voicing
    /// key's toggle: the knob's colour off, or — on a triad knob — the
    /// sevenths on, as the old 7ths key did.
    #[must_use]
    pub const fn over(self, knob: Colour, flip: bool) -> Colour {
        match (self, knob, flip) {
            (Self::Plain, knob, false) => knob,
            (Self::Plain, Self::Plain, true) => Self::Seventh,
            (Self::Plain, _, true) => Self::Plain,
            (own, _, _) => own,
        }
    }

    /// The colour `t` takes, with "in key" worked out in `home`'s key:
    /// major for a major start chord, natural minor for a minor one.
    #[must_use]
    pub const fn on(self, t: Triad, home: Triad) -> Colour {
        if !matches!(self, Self::InKey) {
            return self;
        }
        let key = scale_mask(home.root, if home.minor { scales::AEOLIAN } else { scales::IONIAN });
        if !t.minor && key & 1 << ((t.root + 10) % 12) != 0 { Self::Dom7 } else { Self::Seventh }
    }

    /// The chord's tones as pitch classes, root first, and how many — with
    /// "in key" worked out in `home`'s key.
    #[must_use]
    pub fn tones(self, t: Triad, home: Triad) -> ([u8; MAX_TONES], usize) {
        let pc = |i: u8| (t.root + i) % 12;
        let [r, third, fifth] = t.tones();
        let seventh = t.seventh();
        let picked: &[u8] = match self.on(t, home) {
            Self::Plain => &[r, third, fifth],
            // "In key" never stays itself (see `on`); it is here only so
            // the match is whole, as the seventh it most often is.
            Self::Seventh | Self::InKey => &[r, third, fifth, seventh],
            Self::Dom7 => &[r, pc(4), fifth, pc(10)],
            Self::Add9 => &[r, third, fifth, pc(2)],
            Self::Sus2 => &[r, pc(2), fifth],
            Self::Sus4 => &[r, pc(5), fifth],
            Self::Ninth => &[r, third, fifth, seventh, pc(2)],
            Self::Eleventh if t.minor => &[r, third, fifth, seventh, pc(2), pc(5)],
            Self::Eleventh => &[r, third, seventh, pc(2), pc(6)],
            Self::Thirteenth => &[r, third, seventh, pc(2), pc(9)],
            Self::Sixth => &[r, third, fifth, pc(9)],
            Self::Dim => &[r, pc(3), pc(6)],
            Self::Dim7 => &[r, pc(3), pc(6), pc(9)],
            Self::HalfDim => &[r, pc(3), pc(6), pc(10)],
            Self::Aug => &[r, pc(4), pc(8)],
        };
        let mut tones = [0; MAX_TONES];
        tones[..picked.len()].copy_from_slice(picked);
        (tones, picked.len())
    }

    /// How the chord vocabulary writes it after the root, "in key" worked
    /// out in `home`'s key.
    #[must_use]
    pub const fn suffix(self, t: Triad, home: Triad) -> &'static str {
        match (self.on(t, home), t.minor) {
            (Self::Plain, false) => "",
            (Self::Plain, true) => "m",
            (Self::Seventh | Self::InKey, false) => "maj7",
            (Self::Seventh | Self::InKey, true) => "m7",
            (Self::Dom7, _) => "7",
            (Self::Add9, false) => "add9",
            (Self::Add9, true) => "madd9",
            (Self::Sus2, _) => "sus2",
            (Self::Sus4, _) => "sus4",
            (Self::Ninth, false) => "maj9",
            (Self::Ninth, true) => "m9",
            (Self::Eleventh, false) => "maj9#11",
            (Self::Eleventh, true) => "m11",
            (Self::Thirteenth, false) => "maj13",
            (Self::Thirteenth, true) => "m13",
            (Self::Sixth, false) => "6",
            (Self::Sixth, true) => "m6",
            (Self::Dim, _) => "dim",
            (Self::Dim7, _) => "dim7",
            (Self::HalfDim, _) => "m7b5",
            (Self::Aug, _) => "aug",
        }
    }

    /// Its mark on the key map, after the move's tag — for the colours the
    /// layers' keys land with.
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            Self::Seventh => "7",
            Self::Dom7 => "dom",
            Self::Add9 => "9",
            Self::Sus2 => "s2",
            Self::Sus4 => "s4",
            _ => "",
        }
    }
}
