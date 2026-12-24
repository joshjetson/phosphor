//! The pads: a grid of a controller laid on the lattice, one pad a note.
//!
//! A pad's column runs along the fifths and its row up the major thirds,
//! so the pad at column `c`, row `r` is `7c + 4r` semitones above the
//! bottom-left pad. Three pads that all touch make a triad, and every chord
//! is the same shape in every key: a pad, the pad to its right and the pad
//! above it are a major triad (an L), and a pad, the one to its right and
//! the one below that are a minor one.
//!
//! The controller says which pad it is by the note it sends. The layouts
//! here are the ones pad controllers ship with: rows of four or eight from
//! a first note, a row's notes running left to right and the rows bottom to
//! top (MPK, Maschine, Push's user mode, the Deck), and the Launchpad's
//! Programmer mode, whose pad in row `r`, column `c` sends `11 + 10r + c`.
//! Notes off the grid are not pads and pass through.
//!
//! The grid scrolls over the lattice: the arrows move the bottom-left pad
//! a fifth across or a major third up. Since the lattice repeats, where
//! the grid lies is only which note that pad plays.

/// The Launchpad's arrow buttons in Programmer mode: up, down, left,
/// right.
pub const ARROW_CCS: [u8; 4] = [91, 92, 93, 94];

/// The grid layouts the pads knob steps through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    /// Four by four, rows of four from the first note.
    Four,
    /// Four rows of eight from the first note.
    FourByEight,
    /// Eight by eight, rows of eight from the first note.
    Eight,
    /// Eight by eight in Launchpad Programmer mode.
    Launchpad,
}

/// Panel words for the pads knob.
pub const GRID_LABELS: [&str; 4] = ["4\u{00d7}4", "4\u{00d7}8", "8\u{00d7}8", "lpad"];

impl Grid {
    #[must_use]
    pub const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Four,
            1 => Self::FourByEight,
            2 => Self::Eight,
            _ => Self::Launchpad,
        }
    }

    #[must_use]
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// Columns and rows.
    #[must_use]
    pub const fn size(self) -> (u8, u8) {
        match self {
            Self::Four => (4, 4),
            Self::FourByEight => (8, 4),
            Self::Eight | Self::Launchpad => (8, 8),
        }
    }

    /// How far apart two rows' notes are, and the bottom-left pad's note
    /// given the first knob — fixed for the Launchpad.
    #[must_use]
    pub const fn stride_and_base(self, first: u8) -> (u8, u8) {
        match self {
            Self::Launchpad => (10, 11),
            _ => (self.size().0, first),
        }
    }

    /// The pad a note is, as (column, row), or `None` for a note off the
    /// grid.
    #[must_use]
    pub fn pad_of(self, note: u8, first: u8) -> Option<(u8, u8)> {
        let (cols, rows) = self.size();
        let (stride, base) = self.stride_and_base(first);
        let at = note.checked_sub(base)?;
        let (c, r) = (at % stride, at / stride);
        (c < cols && r < rows).then_some((c, r))
    }

    /// The note a pad sends.
    #[must_use]
    pub fn note_of(self, (c, r): (u8, u8), first: u8) -> Option<u8> {
        let (stride, base) = self.stride_and_base(first);
        let note = u16::from(base) + u16::from(stride) * u16::from(r) + u16::from(c);
        u8::try_from(note).ok().filter(|&n| n <= 127)
    }

    /// The layout whose rows are `stride` notes apart, keeping the rows
    /// the grid has where two layouts share a stride: what learning the
    /// bottom-left pad and the one above it finds.
    #[must_use]
    pub const fn with_stride(self, stride: u8) -> Option<Self> {
        match (stride, self) {
            (4, _) => Some(Self::Four),
            (8, Self::FourByEight) => Some(Self::FourByEight),
            (8, _) => Some(Self::Eight),
            (10, _) => Some(Self::Launchpad),
            _ => None,
        }
    }
}

/// The pitch class a pad plays when the bottom-left pad plays `corner`.
#[must_use]
pub const fn pad_pitch(corner: u8, (c, r): (u8, u8)) -> u8 {
    ((corner as u16 + 7 * c as u16 + 4 * r as u16) % 12) as u8
}

/// The lattice point of the bottom-left pad when it plays `corner`: along
/// the row of fifths through C, so the grid is drawn where the lattice has
/// that note.
#[must_use]
pub const fn corner_point(corner: u8) -> i32 {
    // Seven fifths up is a semitone up, so `7k` fifths along is `k`
    // semitones up.
    ((corner as i32 % 12) * 7) % 12
}

/// What the bottom-left pad plays after an arrow: a fifth either way
/// across, a major third either way up and down. `None` for any other
/// controller.
#[must_use]
pub const fn scrolled(corner: u8, cc: u8) -> Option<u8> {
    let step = match cc {
        91 => 4,
        92 => 8,
        93 => 5,
        94 => 7,
        _ => return None,
    };
    // The arrows move the view, as they do over Live's session grid: up
    // shows the row above, so the corner plays what the pad above it did.
    Some((corner + step) % 12)
}
