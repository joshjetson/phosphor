//! The cabinet round the rotors and the microphones in front of it.
//!
//! What was measured (V: Smith, Serafin, Abel and Berners, DAFx-02, on a
//! Leslie horn): the horn's sound reaches a microphone as a fixed leak from
//! the horn's base, arriving first and unmodulated, then the horn mouth's
//! own, louder as the mouth faces the microphone and losing its highs
//! faster than its lows as it turns away; and early reflections off the
//! cabinet's walls arrive as more moving sources. The drum, a rotating
//! baffle over a fixed woofer, mostly throbs: its level and its top move
//! with the baffle's angle, with only a small Doppler shift. Two
//! microphones either side of the horn and one on the drum is how the stage
//! records it (V: Wikipedia, Leslie speaker).
//!
//! The geometry and the amounts are estimates (E): setBfree's published
//! horn and drum radii (0.17 m, 0.22 m) and horn leak (0.15); microphones
//! 0.6 m from each rotor's axis; two wall reflections; the levels and the
//! corners below.

use crate::filter::OnePole;

/// Each rotor's mouth radius, and the microphones' distance from the axis.
pub(crate) const HORN_RADIUS: f64 = 0.17;
pub(crate) const DRUM_RADIUS: f64 = 0.22;
pub(crate) const MIC_DISTANCE: f64 = 0.6;

/// How far round the axis the drum's sound comes from: the radius its
/// Doppler shift is read at (E).
///
/// The horn's mouth is a small source that really travels its radius. The
/// drum's woofer stays put: it fires down into the drum, and what turns is
/// the scoop that throws the sound out sideways. At the drum's wavelengths,
/// 0.4 m at the crossover and metres below it, against a drum 0.4 m across
/// inside a closed lower cabinet, the sound wraps round the baffle and
/// leaves through the louvres from nearly the axis; only part of it is
/// steered by the scoop. Taken as about a quarter of the drum's radius,
/// which puts the drum's own Doppler near 9 cents fast against the horn's
/// 36. The throb's moving corner adds about as much again (its delay rises
/// as the scoop turns away, in step with the path), so the bass wavers by
/// roughly half what the treble does, and its level and top move far more:
/// the throb, not a pitch, as the drum is described.
pub(crate) const DRUM_SWING: f64 = 0.05;

/// A rotor's level turned fully away from a microphone, as a fraction of
/// its level facing it: the horn about 9 dB down, the drum 6.
pub(crate) const HORN_AWAY: f64 = 0.35;
pub(crate) const DRUM_AWAY: f64 = 0.5;

/// The horn's base leak, as a share of the horn.
pub(crate) const BASE_LEAK: f64 = 0.15;

/// A wall's reflection of the horn: a microphone seen in the wall, at
/// `angle` from the real one, the extra path to it, and how much of the
/// horn comes back.
pub(crate) struct Reflection {
    pub angle: f64,
    pub extra: f64,
    pub gain: f64,
}

pub(crate) const REFLECTIONS: [Reflection; 2] = [
    Reflection { angle: 2.0 * std::f64::consts::FRAC_PI_3, extra: 0.30, gain: 0.30 },
    Reflection { angle: -2.0 * std::f64::consts::FRAC_PI_3, extra: 0.45, gain: 0.20 },
];

/// The longest path any read takes, in metres: a rotor's far side plus the
/// longest reflection's extra, with room to spare.
pub(crate) const LONGEST_PATH: f64 = 2.0;

/// A low-pass whose corner follows a mouth round: open facing the
/// microphone, closed turned away.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Tilt {
    pole: OnePole,
    facing: f64,
    away: f64,
}

impl Tilt {
    pub(crate) fn new((facing_hz, away_hz): (f64, f64), sample_rate: f64) -> Self {
        Self {
            pole: OnePole::default(),
            facing: OnePole::coefficient(facing_hz, sample_rate),
            away: OnePole::coefficient(away_hz, sample_rate),
        }
    }

    /// One sample, the mouth at `facing` (a cosine). The coefficient moves
    /// on a straight line between its two ends: a corner that moves
    /// smoothly with the angle, for no `exp` a sample.
    /// Whether its memory is empty.
    pub(crate) fn is_silent(&self) -> bool {
        self.pole.is_silent()
    }

    #[inline]
    pub(crate) fn play(&mut self, x: f64, facing: f64) -> f64 {
        let a = self.away + (self.facing - self.away) * 0.5 * (1.0 + facing);
        let out = self.pole.low(x, a);
        self.pole.let_go(x);
        out
    }
}

/// The horn's top, facing and turned away; the drum's throb (E).
pub(crate) const HORN_TILT: (f64, f64) = (16_000.0, 3_000.0);
pub(crate) const DRUM_THROB: (f64, f64) = (1_500.0, 400.0);
