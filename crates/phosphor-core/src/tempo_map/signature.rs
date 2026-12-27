//! A time signature: how many beats a bar holds, how a typed one is read,
//! and which of its beats the metronome clicks.

use super::PPQ;

/// A time signature: `num` beats of a `den`th note to the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Signature {
    pub num: u8,
    pub den: u8,
}

impl Default for Signature {
    fn default() -> Self {
        Self::COMMON
    }
}

impl std::fmt::Display for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// How loud a click is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    /// Beat one of a bar.
    Downbeat,
    /// Every other click.
    Beat,
}

impl Signature {
    /// Four four.
    pub const COMMON: Self = Self { num: 4, den: 4 };

    /// The most beats a bar may have. Also what keeps [`Signature::clicks`]
    /// inside one `u32`.
    pub const MAX_NUM: u8 = 32;

    /// A signature, if it is one Phosphor can count: 1 to 32 beats over a
    /// half, quarter, eighth or sixteenth note.
    #[must_use]
    pub fn new(num: u8, den: u8) -> Option<Self> {
        ((1..=Self::MAX_NUM).contains(&num) && matches!(den, 2 | 4 | 8 | 16)).then_some(Self { num, den })
    }

    /// What a signature that will not read is told: short enough for the
    /// smallest terminal's message line with a key after it.
    pub const SAY: &'static str = "time sig like 3/4 or 6/8, over 2, 4, 8 or 16";

    /// Read "7/8" — or "7 8", "7-8", "7:8", the ways a hand types it when
    /// the slash is a shift away. The error is the sentence to show the
    /// player.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut parts = text.split(['/', ' ', '-', ':']).filter(|p| !p.is_empty());
        let (Some(num), Some(den), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(Self::SAY);
        };
        let num = num.parse::<u8>().map_err(|_| Self::SAY)?;
        let den = den.parse::<u8>().map_err(|_| Self::SAY)?;
        Self::new(num, den).ok_or(Self::SAY)
    }

    /// One beat — one `den`th note — in ticks.
    #[must_use]
    pub const fn beat_ticks(self) -> i64 {
        4 * PPQ / self.den as i64
    }

    /// One whole bar in ticks.
    #[must_use]
    pub const fn bar_ticks(self) -> i64 {
        self.num as i64 * self.beat_ticks()
    }

    /// Which beats of a bar the metronome clicks, as a bit per beat.
    ///
    /// Quarter and half-note meters click every beat. Eighth and sixteenth
    /// meters click where their groups begin, because that is the pulse a
    /// player counts — a 6/8 is felt in two, not in six:
    ///
    /// * a multiple of three (3, 6, 9, 12…) — groups of three;
    /// * 5 — 3+2; 7 — 2+2+3; 8 — 3+3+2;
    /// * anything else — twos, with a three at the end when it is odd.
    #[must_use]
    pub fn clicks(self) -> u32 {
        let num = u32::from(self.num);
        if self.den <= 4 {
            return if num >= 32 { u32::MAX } else { (1u32 << num) - 1 };
        }
        let groups: &[u32] = match num {
            n if n % 3 == 0 => &[3],
            5 => &[3, 2],
            7 => &[2, 2, 3],
            8 => &[3, 3, 2],
            _ => &[2],
        };
        let mut mask = 0u32;
        let mut beat = 0u32;
        let mut i = 0usize;
        while beat < num {
            mask |= 1 << beat;
            // Repeating the last group, and an odd tail of twos ending in a
            // three rather than a lone one.
            let group = groups[i.min(groups.len() - 1)];
            let group = if groups.len() == 1 && group == 2 && num - beat == 3 { 3 } else { group };
            beat += group;
            i += 1;
        }
        mask
    }
}
