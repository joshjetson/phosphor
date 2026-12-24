//! The tone network: pitch classes on a triangular lattice, and the triads
//! its triangles are.
//!
//! Fifths run along one axis and major thirds along another, so the note
//! at lattice point `(x, y)` is `7x + 4y` semitones above C. Each unit
//! cell splits into two triangles: the one pointing up holds a root, the
//! fifth beside it and the major third above — a major triad — and the one
//! pointing down holds a minor triad. Two triangles that share an edge
//! share two notes, and the three edge-flips are the neo-Riemannian moves:
//! P keeps the fifth and moves the third (C to Cm), R keeps the major
//! third's two notes (C to Am), L keeps the minor third's (C to Em). Each
//! moves exactly one note, by a semitone or a tone.
//!
//! Twelve pitch classes repeat, so the lattice is a torus: the point three
//! thirds up, or four fifths across and one third down, is the same note.
//! Everything here is arithmetic on small integers, fit for the audio
//! thread; the panel draws from the same geometry.

/// A major or minor triad, by root pitch class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Triad {
    /// Pitch class of the root, 0 = C.
    pub root: u8,
    pub minor: bool,
}

impl Triad {
    pub const C: Triad = Triad::new(0, false);

    #[must_use]
    pub const fn new(root: u8, minor: bool) -> Self {
        Self { root: root % 12, minor }
    }

    /// One of the 24, by index: root × 2, plus one for minor.
    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        Self::new((index / 2) % 12, index % 2 == 1)
    }

    #[must_use]
    pub const fn index(self) -> u8 {
        self.root * 2 + self.minor as u8
    }

    /// The third's interval above the root.
    #[must_use]
    pub const fn third(self) -> u8 {
        if self.minor { 3 } else { 4 }
    }

    /// Root, third and fifth, as pitch classes.
    #[must_use]
    pub const fn tones(self) -> [u8; 3] {
        [self.root, (self.root + self.third()) % 12, (self.root + 7) % 12]
    }

    /// The tones as a pitch-class mask, bit 0 = C.
    #[must_use]
    pub const fn mask(self) -> u16 {
        let [a, b, c] = self.tones();
        1 << a | 1 << b | 1 << c
    }

    /// The seventh the lattice gives it: the note of the neighbour that
    /// keeps its upper two notes — L's for a major triad (C and Em make
    /// Cmaj7), R's for a minor one (Am and C make Am7). Drawn, the chord
    /// is the two triangles together.
    #[must_use]
    pub const fn seventh(self) -> u8 {
        (self.root + if self.minor { 10 } else { 11 }) % 12
    }

    /// The neighbour the seventh comes from.
    #[must_use]
    pub const fn seventh_partner(self) -> Triad {
        if self.minor { self.r() } else { self.l() }
    }

    /// Parallel: the same root, the other quality.
    #[must_use]
    pub const fn p(self) -> Triad {
        Self::new(self.root, !self.minor)
    }

    /// Relative: C and Am, the third's two notes kept.
    #[must_use]
    pub const fn r(self) -> Triad {
        if self.minor { Self::new(self.root + 3, false) } else { Self::new(self.root + 9, true) }
    }

    /// Leading-tone exchange: C and Em, the minor third's two notes kept.
    #[must_use]
    pub const fn l(self) -> Triad {
        if self.minor { Self::new(self.root + 8, false) } else { Self::new(self.root + 4, true) }
    }

    /// The same quality `semitones` higher.
    #[must_use]
    pub const fn transposed(self, semitones: u8) -> Triad {
        Self::new(self.root + semitones % 12, self.minor)
    }

    /// Its Roman numeral counted from `home`'s root, the case its quality:
    /// A♭ from C is ♭VI, Am is vi, C from Am is ♭III.
    #[must_use]
    pub const fn numeral(self, home: Triad) -> &'static str {
        const MAJOR: [&str; 12] = ["I", "bII", "II", "bIII", "III", "IV", "#IV", "V", "bVI", "VI", "bVII", "VII"];
        const MINOR: [&str; 12] = ["i", "bii", "ii", "biii", "iii", "iv", "#iv", "v", "bvi", "vi", "bvii", "vii"];
        let degree = ((self.root + 12 - home.root) % 12) as usize;
        if self.minor { MINOR[degree] } else { MAJOR[degree] }
    }
}

/// The note at lattice point `(x, y)`: `x` fifths and `y` major thirds
/// above C.
#[must_use]
pub const fn pitch_at(x: i32, y: i32) -> u8 {
    (7 * x + 4 * y).rem_euclid(12) as u8
}

/// One triangle of the lattice: the cell's corner, and which half.
///
/// The up triangle of cell `(x, y)` has its root at `(x, y)`, its fifth at
/// `(x + 1, y)` and its third at `(x, y + 1)`; the down triangle shares
/// that third and fifth and adds `(x + 1, y + 1)`, its root at `(x, y + 1)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    /// The up triangle (major), not the down one (minor).
    pub up: bool,
}

impl Cell {
    /// The three corners.
    #[must_use]
    pub const fn corners(self) -> [(i32, i32); 3] {
        let (x, y) = (self.x, self.y);
        if self.up {
            [(x, y), (x + 1, y), (x, y + 1)]
        } else {
            [(x, y + 1), (x + 1, y + 1), (x + 1, y)]
        }
    }

    /// The triad it holds.
    #[must_use]
    pub const fn triad(self) -> Triad {
        let (rx, ry) = self.corners()[0];
        Triad::new(pitch_at(rx, ry), !self.up)
    }

    /// Where its centre sits in lattice units — fifths across, thirds up.
    #[must_use]
    pub fn centre(self) -> (f64, f64) {
        let c = self.corners();
        let x = f64::from(c[0].0 + c[1].0 + c[2].0) / 3.0;
        let y = f64::from(c[0].1 + c[1].1 + c[2].1) / 3.0;
        (x, y)
    }

    /// The copy of `triad` on the lattice nearest to `near` (in lattice
    /// units): the torus unrolled, so a walk drawn step by step stays one
    /// connected path. A fixed search of the periods around the point.
    #[must_use]
    pub fn nearest(triad: Triad, near: (f64, f64)) -> Cell {
        // One copy: the root `x` fifths along the row y = 0 (the down
        // triangle's root is its cell's upper-left corner). The rest are
        // that one moved by whole periods, i·(4, −1) + j·(0, 3).
        let root_x = (0..12).find(|&x| pitch_at(x, 0) == triad.root).unwrap_or(0);
        let base = Cell { x: root_x, y: if triad.minor { -1 } else { 0 }, up: !triad.minor };
        let (bx, by) = base.centre();
        let i0 = ((near.0 - bx) / 4.0).round() as i32;
        let j0 = ((near.1 - by + f64::from(i0)) / 3.0).round() as i32;
        let mut best = base;
        let mut best_d = f64::MAX;
        // The rounding lands within a period of the answer; the copies
        // around it are tried, the nearest on the screen winning.
        for i in i0 - 1..=i0 + 1 {
            for j in j0 - 1..=j0 + 1 {
                let cell = Cell { x: base.x + 4 * i, y: base.y - i + 3 * j, up: base.up };
                let d = screen_distance(cell.centre(), near);
                if d < best_d {
                    best_d = d;
                    best = cell;
                }
            }
        }
        best
    }

    /// The three triangles sharing an edge with this one, as P, L and R
    /// would reach them — the same triads [`Triad::p`], [`Triad::l`] and
    /// [`Triad::r`] name, placed beside this copy.
    #[must_use]
    pub fn neighbour(self, triad: Triad) -> Cell {
        Cell::nearest(triad, self.centre())
    }
}

/// A lattice point where the screen draws it: each row up shifts half a
/// step right, and rows sit √3/2 apart, so the triangles are equilateral.
/// `y` grows upward.
fn on_screen(p: (f64, f64)) -> (f64, f64) {
    (p.0 + p.1 / 2.0, p.1 * 0.866_025_4)
}

/// The squared distance between two lattice points as the eye sees it.
#[must_use]
pub fn screen_distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (ax, ay) = on_screen(a);
    let (bx, by) = on_screen(b);
    (ax - bx).powi(2) + (ay - by).powi(2)
}
