//! How short a slice may be: the `shortest` row of a transient chop.
//!
//! A hit closer than this to the cut before it joins that cut's slice —
//! the flam and its echo, the hat a sixteenth after the kick — so a busy
//! recording can be cut into fewer, longer pieces without turning the
//! sensitivity down and losing the quiet hits that stand alone. Short
//! lengths in milliseconds, then note lengths at the tempo the slices play
//! at, the way Live's and Logic's slicers offer them.
//!
//! Nothing shorter than a flam: detection itself keeps every cut that far
//! from the next (see [`MIN_GAP_MS`]), so a shorter setting would be a row
//! that changes nothing.

use super::markers::{ms_to_frames, MIN_GAP_MS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shortest {
    /// What detection itself keeps cuts apart by: a flam.
    #[default]
    Ms40,
    Ms60,
    Ms80,
    Ms120,
    ThirtySecond,
    Sixteenth,
    Eighth,
    Beat,
}

impl Shortest {
    pub const ALL: [Shortest; 8] = [
        Self::Ms40,
        Self::Ms60,
        Self::Ms80,
        Self::Ms120,
        Self::ThirtySecond,
        Self::Sixteenth,
        Self::Eighth,
        Self::Beat,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Ms40 => "40 ms",
            Self::Ms60 => "60 ms",
            Self::Ms80 => "80 ms",
            Self::Ms120 => "120 ms",
            Self::ThirtySecond => "1/32",
            Self::Sixteenth => "1/16",
            Self::Eighth => "1/8",
            Self::Beat => "a beat",
        }
    }

    /// The stable name the remembered settings keep it under.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::ThirtySecond => "1/32",
            Self::Sixteenth => "1/16",
            Self::Eighth => "1/8",
            Self::Beat => "beat",
            other => other.label().trim_end_matches(" ms"),
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Its length in frames at `rate`, a note length at `bpm`.
    #[must_use]
    pub fn frames(self, rate: f32, bpm: f64) -> u64 {
        let ms = |ms: f32| ms_to_frames(ms, rate);
        let beat = f64::from(rate.max(1.0)) * 60.0 / bpm.clamp(1.0, 1_000.0);
        match self {
            Self::Ms40 => ms(MIN_GAP_MS),
            Self::Ms60 => ms(60.0),
            Self::Ms80 => ms(80.0),
            Self::Ms120 => ms(120.0),
            Self::ThirtySecond => (beat / 8.0) as u64,
            Self::Sixteenth => (beat / 4.0) as u64,
            Self::Eighth => (beat / 2.0) as u64,
            Self::Beat => beat as u64,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_in_ms_and_in_notes() {
        assert_eq!(Shortest::default().frames(48_000.0, 120.0), 1_920);
        assert_eq!(Shortest::Beat.frames(48_000.0, 120.0), 24_000);
        assert_eq!(Shortest::Sixteenth.frames(48_000.0, 120.0), 6_000);
        assert_eq!(Shortest::Ms60.frames(44_100.0, 90.0), 2_646);
        for s in Shortest::ALL {
            assert_eq!(Shortest::from_key(s.key()), Some(s), "{s:?}");
        }
    }
}
