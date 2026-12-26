//! Every knob's law: how a position on the panel, 0 to 1, becomes the unit
//! the voice runs in. One function per law, used by the voice, by the
//! panel's readouts and by the pictures alike, so the number a player reads
//! is the one the sound is made with.
//!
//! A modulation moves a knob along its own travel and the law here turns
//! the result back into units — the contract the track LFOs keep — so an
//! LFO on cutoff swings in octaves and one on an envelope time in the time
//! knob's own curve.

/// The exponential power curve `(e^{p·t} − 1)/(e^p − 1)` on `t` 0..1: a
/// straight line at `p` = 0, bowing below it for positive `p` and above it
/// for negative. The unison spread and the envelope segments both bend
/// through it.
#[inline]
#[must_use]
pub fn power_scale(t: f64, p: f64) -> f64 {
    if p.abs() < 1.0e-3 {
        return t;
    }
    (p * t).exp_m1() / p.exp_m1()
}

/// The longest an envelope segment runs, in seconds.
pub const MAX_SEGMENT_SECONDS: f64 = 30.0;

/// An envelope time: a cubic law, so the bottom of the knob — where
/// attacks and plucks live — has room: 1 ms at 3 %, 30 ms at 10 %, 3.75 s
/// half way, 30 s at the top.
#[must_use]
pub fn segment_seconds(knob: f32) -> f64 {
    MAX_SEGMENT_SECONDS * f64::from(knob.clamp(0.0, 1.0)).powi(3)
}

/// The knob that gives `seconds` on [`segment_seconds`]'s law.
#[must_use]
pub fn segment_knob(seconds: f64) -> f32 {
    (seconds / MAX_SEGMENT_SECONDS).clamp(0.0, 1.0).cbrt() as f32
}

/// The longest a glide takes, in seconds.
pub const MAX_GLIDE_SECONDS: f64 = 5.0;

/// A glide's time, on the envelope's cubic law with a shorter top.
#[must_use]
pub fn glide_seconds(knob: f32) -> f64 {
    MAX_GLIDE_SECONDS * f64::from(knob.clamp(0.0, 1.0)).powi(3)
}

/// How bent the envelope curves reach at either end of their knob: the
/// power curve's exponent.
const MAX_BEND: f64 = 8.0;

/// A segment's curve, from its bipolar knob: the centre a straight line,
/// and — one rule for every segment — the positive side moving fast first
/// and easing in, which on a fall is the natural exponential decay and on
/// an attack a snappy rise. Returned as the power curve's exponent.
#[must_use]
pub fn curve_bend(knob: f32) -> f64 {
    -MAX_BEND * bipolar(knob)
}

/// A bipolar knob's value, −1 to 1, the centre zero.
#[must_use]
pub fn bipolar(knob: f32) -> f64 {
    2.0 * f64::from(knob.clamp(0.0, 1.0)) - 1.0
}

/// The knob for a bipolar value −1..1.
#[must_use]
pub const fn bipolar_knob(value: f32) -> f32 {
    0.5 + 0.5 * value
}

/// The filter's corner: 20 Hz to 20 kHz, evenly in octaves along the knob.
#[must_use]
pub fn cutoff_hz(knob: f32) -> f64 {
    20.0 * 1_000f64.powf(f64::from(knob.clamp(0.0, 1.0)))
}

/// The knob that puts the corner at `hz`.
#[must_use]
pub fn cutoff_knob(hz: f64) -> f32 {
    ((hz / 20.0).log10() / 3.0).clamp(0.0, 1.0) as f32
}

/// The highest a filter's Q reaches, at the top of the resonance knob:
/// a sharp ring, short of running away.
const MAX_Q: f64 = 30.0;

/// A filter section's Q from the resonance knob, starting at `flat` — the
/// section's own Q with no resonance — and rising evenly in ratio to the
/// top, so each step of the knob sharpens the peak by the same amount.
#[must_use]
pub fn resonance_q(knob: f32, flat: f64) -> f64 {
    flat * (MAX_Q / flat).powf(f64::from(knob.clamp(0.0, 1.0)))
}

/// The most the drive lifts the filter's input, in decibels.
pub const MAX_DRIVE_DB: f64 = 24.0;

/// The drive's lift in decibels; zero is the drive stage out of the path.
#[must_use]
pub fn drive_db(knob: f32) -> f64 {
    MAX_DRIVE_DB * f64::from(knob.clamp(0.0, 1.0))
}

/// The slowest and fastest an LFO runs, in hertz.
pub const LFO_HZ: (f64, f64) = (0.01, 100.0);

/// An LFO's rate: 0.01 Hz to 100 Hz, evenly in decades — 1 Hz half way.
#[must_use]
pub fn lfo_hz(knob: f32) -> f64 {
    LFO_HZ.0 * (LFO_HZ.1 / LFO_HZ.0).powf(f64::from(knob.clamp(0.0, 1.0)))
}

/// The knob that gives an LFO `hz`.
#[must_use]
pub fn lfo_knob(hz: f64) -> f32 {
    ((hz / LFO_HZ.0).log10() / (LFO_HZ.1 / LFO_HZ.0).log10()).clamp(0.0, 1.0) as f32
}

/// The longest an LFO's rise and its smoothing take, in seconds.
pub const MAX_RISE_SECONDS: f64 = 10.0;
pub const MAX_SMOOTH_SECONDS: f64 = 1.0;

/// An LFO's fade-in time, on the cubic law.
#[must_use]
pub fn rise_seconds(knob: f32) -> f64 {
    MAX_RISE_SECONDS * f64::from(knob.clamp(0.0, 1.0)).powi(3)
}

/// An LFO's smoothing time constant, on the cubic law.
#[must_use]
pub fn smooth_seconds(knob: f32) -> f64 {
    MAX_SMOOTH_SECONDS * f64::from(knob.clamp(0.0, 1.0)).powi(3)
}

/// The widest unison detune, the outer voices' distance from the note in
/// cents at the top of the knob: the stack spans two semitones.
pub const MAX_DETUNE_CENTS: f64 = 100.0;

/// Unison detune in cents: squared, for fine control near zero where
/// chorus and supersaw live — 35 % is ±12 cents.
#[must_use]
pub fn detune_cents(knob: f32) -> f64 {
    MAX_DETUNE_CENTS * f64::from(knob.clamp(0.0, 1.0)).powi(2)
}

/// The fine tune, ±100 cents with the centre in tune.
#[must_use]
pub fn fine_cents(knob: f32) -> f64 {
    100.0 * bipolar(knob)
}

/// A source's level as a gain: the knob squared, so the travel feels even
/// in loudness — 70 % is about −6 dB, half way −12 dB.
#[must_use]
pub fn level_gain(knob: f32) -> f64 {
    f64::from(knob.clamp(0.0, 1.0)).powi(2)
}

/// The output volume's range in decibels, the bottom of the knob silent.
pub const VOLUME_DB: (f64, f64) = (-60.0, 6.0);

/// The output volume in decibels, or `None` at the bottom of the knob.
#[must_use]
pub fn volume_db(knob: f32) -> Option<f64> {
    (knob > 0.0).then(|| VOLUME_DB.0 + (VOLUME_DB.1 - VOLUME_DB.0) * f64::from(knob.min(1.0)))
}

/// The knob for a volume of `db`.
#[must_use]
pub const fn volume_knob(db: f64) -> f32 {
    ((db - VOLUME_DB.0) / (VOLUME_DB.1 - VOLUME_DB.0)) as f32
}

/// A note's frequency, for a pitch in semitones (MIDI's numbering, so
/// 69.0 is A4 at 440 Hz) that may sit between notes.
#[must_use]
pub fn note_hz(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}
