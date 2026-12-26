//! The formant filter: three resonances placed where a voice puts them,
//! morphing through the vowels A, E, I, O, U.
//!
//! Each vowel's three formants and their levels are the averages Peterson
//! and Barney measured for men's voices (1952) — published measurements,
//! the numbers only. Between two vowels the frequencies and the levels (in
//! decibels) move in straight lines. The three bands are the crate's
//! state-variable bandpass, normalised to their level at the centre, run
//! side by side; the resonance sharpens all three.

/// The vowels in the order the morph passes them.
pub const VOWELS: [char; 5] = ['A', 'E', 'I', 'O', 'U'];

/// Each vowel's three formants, in hertz, and their levels, in decibels:
/// /ɑ/ (hod), /ɛ/ (head), /i/ (heed), /ɔ/ (hawed), /u/ (who'd).
const FORMANTS: [([f64; 3], [f64; 3]); 5] = [
    ([730.0, 1090.0, 2440.0], [-1.0, -5.0, -28.0]),
    ([530.0, 1840.0, 2480.0], [-2.0, -17.0, -24.0]),
    ([270.0, 2290.0, 3010.0], [-4.0, -24.0, -28.0]),
    ([570.0, 840.0, 2410.0], [0.0, -7.0, -34.0]),
    ([300.0, 870.0, 2240.0], [-3.0, -19.0, -43.0]),
];

/// How sharp the bands are with no resonance, and at the most.
const Q_RANGE: (f64, f64) = (4.0, 20.0);

/// Where the morph is: 0 is A, 4 is U.
pub const MORPH_SPAN: f64 = (VOWELS.len() - 1) as f64;

/// The three formants at morph position `at` (0..4): each band's centre in
/// hertz and its gain.
#[must_use]
pub fn bands(at: f64) -> [(f64, f64); 3] {
    let at = at.clamp(0.0, MORPH_SPAN);
    let below = (at as usize).min(VOWELS.len() - 2);
    let toward = at - below as f64;
    let ((f0, l0), (f1, l1)) = (FORMANTS[below], FORMANTS[below + 1]);
    std::array::from_fn(|i| {
        let hz = f0[i] + (f1[i] - f0[i]) * toward;
        let db = l0[i] + (l1[i] - l0[i]) * toward;
        (hz, crate::level::db_to_gain(db))
    })
}

/// The bands' damping (1/Q) at resonance `resonance` (0..1).
#[must_use]
pub fn damping(resonance: f64) -> f64 {
    1.0 / (Q_RANGE.0 + (Q_RANGE.1 - Q_RANGE.0) * resonance.clamp(0.0, 1.0))
}

/// The two vowels around morph position `at` and how far from the first
/// toward the second: what the cutoff knob reads on a formant filter.
#[must_use]
pub fn vowels_at(at: f64) -> (char, char, f64) {
    let at = at.clamp(0.0, MORPH_SPAN);
    let below = (at as usize).min(VOWELS.len() - 2);
    (VOWELS[below], VOWELS[below + 1], at - below as f64)
}
