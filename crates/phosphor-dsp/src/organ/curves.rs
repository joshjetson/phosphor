//! The organ's laws: every number a control turns into, in one place, so the
//! engine, the panel's readings and the face all read a control the same way.
//!
//! **V** marks a number from the instrument (service manual, patent,
//! measurement, or exact arithmetic on those); **E** an estimate, with where
//! it came from.

use super::tonewheel::gears::WHEELS;
use crate::level::db_to_gain;

// ── Drawbars ──

/// The matching transformer's taps, in turns, for drawbar positions 0 to 8:
/// position 0 is the grounded tap, and the eight above it a √2 series, so
/// each step about doubles the intensity (V: Hammond's patent, quoted on
/// HammondWiki's MatchingTransformer page).
const DRAWBAR_TURNS: [f64; 9] = [0.0, 6.0, 8.0, 11.0, 16.0, 22.0, 32.0, 45.0, 64.0];

/// The highest drawbar position.
pub(crate) const DRAWBAR_TOP: f64 = 8.0;

/// A drawbar's gain at `position` (0-8), 1 at full.
///
/// Between two positions the bar's two contacts, joined by a one-ohm
/// resistor, touch both taps, so a bar part way is a mix of its two
/// neighbours rather than a dead spot (V: service manual, "continuous
/// contact" drawbars).
#[must_use]
pub(crate) fn drawbar_gain(position: f64) -> f64 {
    let position = position.clamp(0.0, DRAWBAR_TOP);
    let below = position.floor() as usize;
    let above = (below + 1).min(DRAWBAR_TURNS.len() - 1);
    let between = position - below as f64;
    let turns = DRAWBAR_TURNS[below] + between * (DRAWBAR_TURNS[above] - DRAWBAR_TURNS[below]);
    turns / DRAWBAR_TURNS[DRAWBAR_TURNS.len() - 1]
}

/// How many semitones above the key's 16' pitch each busbar's wheel sounds,
/// 16' to 1' (V: service manual). Key 1, the bottom C, would take its 16'
/// from wheel 1, so busbar `b` of key `k` is wheel `k + BUS_SEMITONES[b]`
/// before foldback.
pub(crate) const BUS_SEMITONES: [usize; 9] = [0, 19, 12, 24, 31, 36, 40, 43, 48];

/// How much of each wheel reaches a busbar, by wheel. E: the top wheels
/// are tapered on the instrument (resistance wires, and from wheel 44 the
/// filter transformers), but no figure for how much was found; this model
/// keeps every wheel level to C6 (wheel 61) and lets the top two and a half
/// octaves fall on a straight line in decibels to −6 dB at the top wheel.
#[must_use]
pub(crate) fn wheel_level(n: usize) -> f32 {
    const FLAT_TO: usize = 61;
    const TOP_DB: f64 = -6.0;
    if n <= FLAT_TO {
        return 1.0;
    }
    let along = (n - FLAT_TO) as f64 / (WHEELS - FLAT_TO) as f64;
    db_to_gain(TOP_DB * along) as f32
}

// ── The pedals ──

/// What each pedal drawbar sounds, as (semitones above the pedal's 16'
/// fundamental, the tap it is wired to in turns). E: the service manual
/// says the pedals have fundamentals and harmonics and no sub-harmonics,
/// and that the lower bar is choked to soften it, but its wiring chart is a
/// figure that was not read. The 16' bar here is the fundamental with its
/// octave and twelfth on falling taps; the 8' bar the octave with three
/// harmonics above it.
pub(crate) const PEDAL_16: [(usize, f64); 3] = [(0, 64.0), (12, 32.0), (19, 16.0)];
pub(crate) const PEDAL_8: [(usize, f64); 4] = [(12, 64.0), (19, 32.0), (24, 22.0), (28, 16.0)];

/// Contacts a pedal closes: the 16' bar's three, then the 8' bar's four.
pub(crate) const PEDAL_CONTACTS: usize = PEDAL_16.len() + PEDAL_8.len();

/// Each pedal contact's gain with both bars at `sixteen` and `eight` (0-8).
#[must_use]
pub(crate) fn pedal_gains(sixteen: f64, eight: f64) -> [f32; PEDAL_CONTACTS] {
    let full = DRAWBAR_TURNS[DRAWBAR_TURNS.len() - 1];
    let mut gains = [0.0; PEDAL_CONTACTS];
    for (gain, (_, turns)) in gains.iter_mut().zip(PEDAL_16) {
        *gain = (drawbar_gain(sixteen) * turns / full) as f32;
    }
    for (gain, (_, turns)) in gains[PEDAL_16.len()..].iter_mut().zip(PEDAL_8) {
        *gain = (drawbar_gain(eight) * turns / full) as f32;
    }
    gains
}

// ── The generator's own controls ──

/// The leakage knob: off at the bottom, then −60 to −30 dB (E: setBfree's
/// default is −40 dB, which is where the knob starts).
#[must_use]
pub(crate) fn leakage_db(knob: f32) -> Option<f64> {
    (knob > 0.0).then(|| -60.0 + 30.0 * f64::from(knob.min(1.0)))
}

/// The tuning knob, ±50 cents on the motor's speed, as a ratio.
#[must_use]
pub(crate) fn tune_ratio(knob: f32) -> f64 {
    2f64.powf(tune_cents(knob) / 1200.0)
}

#[must_use]
pub(crate) fn tune_cents(knob: f32) -> f64 {
    (f64::from(knob.clamp(0.0, 1.0)) - 0.5) * 100.0
}

// ── The preamp ──

/// The expression pedal's range, open to closed: the treble falls 40 dB
/// and the bass half as many, the bass compensation (E: that it exists is
/// V, the service manual; the AO-28's own curves were not measured).
const EXPRESSION_RANGE_DB: f64 = 40.0;

/// The VOLUME tablet's soft position (E).
const SOFT_DB: f64 = -6.0;

/// The gains for an expression pedal at `pedal` (0 closed, 1 open) and the
/// VOLUME tablet: (above the bass shelf, below it).
#[must_use]
pub(crate) fn expression_gains(pedal: f64, soft: bool) -> (f64, f64) {
    let closed_db = -EXPRESSION_RANGE_DB * (1.0 - pedal.clamp(0.0, 1.0));
    let volume_db = if soft { SOFT_DB } else { 0.0 };
    (db_to_gain(closed_db + volume_db), db_to_gain(closed_db * 0.5 + volume_db))
}

/// The drive's range of gain into the preamp's curve.
const DRIVE_DB: f64 = 24.0;

/// The drive knob's decibels into the curve, 0 to +24, or `None` at the
/// bottom of its travel, where the drive is out of the circuit.
#[must_use]
pub(crate) fn drive_db(knob: f32) -> Option<f64> {
    (knob > 0.0).then(|| DRIVE_DB * f64::from(knob.min(1.0)))
}

// ── The Leslie's cabinet controls (E: this model's ranges) ──

/// The horn against the drum, ±12 dB about the middle.
#[must_use]
pub(crate) fn horn_db(knob: f32) -> f64 {
    (f64::from(knob.clamp(0.0, 1.0)) - 0.5) * 24.0
}

/// The motors' time constants as a multiple, ×0.5 to ×2, ×1 in the middle.
#[must_use]
pub(crate) fn ramp_scale(knob: f32) -> f64 {
    2f64.powf((f64::from(knob.clamp(0.0, 1.0)) - 0.5) * 2.0)
}

/// The angle between the two horn microphones, 0° (one microphone) to
/// 180° (either side of the horn).
#[must_use]
pub(crate) fn spread_degrees(knob: f32) -> f64 {
    f64::from(knob.clamp(0.0, 1.0)) * 180.0
}

// ── Output ──

/// How far the level knob lifts at the top of its travel, in decibels: as
/// far as the loudest registration (Big Chords, an eight-note chord at
/// velocity 127) can go and still stay under the master limiter's ceiling,
/// so one organ alone never engages it.
const LEVEL_TOP_DB: f64 = 8.0;

/// The level knob: 0 dB at the middle, down 10 dB at the bottom, up
/// [`LEVEL_TOP_DB`] at the top.
#[must_use]
pub(crate) fn level_db(knob: f32) -> f64 {
    let from_middle = f64::from(knob.clamp(0.0, 1.0)) - 0.5;
    if from_middle <= 0.0 {
        from_middle * 20.0
    } else {
        from_middle * 2.0 * LEVEL_TOP_DB
    }
}
