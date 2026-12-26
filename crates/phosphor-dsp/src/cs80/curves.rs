//! The CS-80's laws: every number a lever turns into, in one place, so the
//! voices, the panel's readings and the pictures all read a lever the same
//! way.
//!
//! **V** marks a number from a Yamaha document — the owner's manual [OM],
//! the adjustment procedure [ADJ], the service manual's IC sheets [SM] — or
//! from Haible's analysis of the filter's schematic [JH]. **E** marks an
//! estimate, with where it came from. Every lever arrives as a knob, 0..1,
//! turned so that up is more (see `panel.rs`).

// A lever on an exponential converter is the crate's `knob::geometric`; a
// centre-zero lever its `knob::bipolar`.
use crate::knob::geometric;

// ── Speeds ──

/// The rate every speed lever passes through at its middle: a 150 ms
/// period, which [ADJ p.17] gives for +5 V on the sub oscillator, the PWM
/// oscillators and the ring modulator alike (V).
pub(crate) const MID_SPEED_HZ: f64 = 1.0 / 0.150;

/// The sub oscillator's top speed: an 18 ms period at FAST (V [ADJ p.17]).
pub(crate) const SUB_TOP_HZ: f64 = 1.0 / 0.018;

/// The PWM oscillators' and the ring modulator's top speed: a 5 ms period
/// (V [ADJ pp.17, 19]).
pub(crate) const FAST_TOP_HZ: f64 = 1.0 / 0.005;

/// A speed lever's rate: exponential through the 150 ms middle to `top_hz`
/// at full, and as far below the middle at the bottom as the top is above
/// it — 0.8 Hz for the sub oscillator, 0.22 Hz for the others. The two
/// anchors are V; the straight exponential line through them is E (the
/// converters are exponential, and the line meets both).
#[must_use]
pub(crate) fn speed_hz(k: f64, top_hz: f64) -> f64 {
    MID_SPEED_HZ * (top_hz / MID_SPEED_HZ).powf(2.0 * k.clamp(0.0, 1.0) - 1.0)
}

/// The chorus's sweep, slow: 0.1 Hz to 1 Hz (E: the manual says only "very
/// slow").
#[must_use]
pub(crate) fn chorus_hz(k: f64) -> f64 {
    geometric(0.1, 1.0, k)
}

/// The tremolo's rate: 1 Hz to a 56 ms period at full (the top is V [ADJ
/// p.21]; the bottom E, the manual's "moderate").
#[must_use]
pub(crate) fn tremolo_hz(k: f64) -> f64 {
    geometric(1.0, 1.0 / 0.056, k)
}

// ── Times ──

/// The VCF envelope's attack: 4 ms at +8 V and 125 ms at +3 V (V [ADJ
/// p.7]), so time doubles about every volt down. The lever is printed SHORT
/// at the bottom and LONG at the top, as up is longer here; its control
/// voltage runs the other way (taken as 10 V at SHORT, 0 V at LONG, E), so
/// it runs from 1.0 ms to 0.99 s through the two anchors at 0.2 and 0.7.
#[must_use]
pub(crate) fn filter_attack_seconds(k: f64) -> f64 {
    let volts = 10.0 * (1.0 - k.clamp(0.0, 1.0));
    let per_volt = (0.125f64 / 0.004).powf(1.0 / 5.0);
    0.004 * per_volt.powf(8.0 - volts)
}

/// The amplifier envelope's attack: 1 ms to 1 s (V [SM 52], IG00159),
/// exponential between (E).
#[must_use]
pub(crate) fn attack_seconds(k: f64) -> f64 {
    geometric(0.001, 1.0, k)
}

/// A decay or release, amplifier or filter: 10 ms to 10 s (V [SM 52] for
/// the IG00159; the filter's IG00152 sheet was not found, so its decay and
/// release take the same range, E).
#[must_use]
pub(crate) fn fall_seconds(k: f64) -> f64 {
    geometric(0.010, 10.0, k)
}

/// The ring modulator's speed envelope's rise: 1 ms to 1 s, which puts its
/// middle at the 31 ms [ADJ p.19] gives for +5 V (V anchor, E range).
#[must_use]
pub(crate) fn ring_attack_seconds(k: f64) -> f64 {
    geometric(0.001, 1.0, k)
}

/// The SUSTAIN lever: how long a released note rings, up to about 10 s at
/// LONG (V [OM p.15]), from 100 ms just above the bottom (E). At the very
/// bottom it adds nothing.
#[must_use]
pub(crate) fn sustain_seconds(k: f64) -> f64 {
    if k <= 0.0 {
        0.0
    } else {
        geometric(0.1, 10.0, k)
    }
}

/// Portamento: the time to move one semitone, 17 ms at SHORT to 160 ms at
/// LONG (V [ADJ p.27]: the glide clock), so LONG crosses the keyboard's
/// five octaves in about ten seconds as [OM p.16] says. At the very bottom
/// there is no glide.
#[must_use]
pub(crate) fn porta_seconds_per_semitone(k: f64) -> f64 {
    if k <= 0.0 {
        0.0
    } else {
        geometric(0.017, 0.160, k)
    }
}

/// How long the initial pitch bend takes to slide up to the note (E: the
/// manual describes the slide but gives no time).
pub(crate) const INITIAL_BEND_SECONDS: f64 = 0.150;

/// How far the initial pitch bend starts below the note at full lever and
/// full velocity, in semitones (E).
pub(crate) const INITIAL_BEND_SEMITONES: f64 = 1.0;

// ── Pitch ──

/// The six footages as frequency ratios to 8': 16' 8' 5⅓' 4' 2⅔' 2'. The
/// VCO is linear in volts and footage is an injected current, so the
/// ratios are exact (positions V [SM 01]; exactness E).
pub(crate) const FEET_RATIOS: [f64; 6] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0];

/// The DETUNE lever's reach on Channel II, either way, in cents (control V
/// [OM p.12]; range E: about half a semitone).
pub(crate) const DETUNE_CENTS: f64 = 50.0;

/// The fine PITCH knob's reach either way, in cents: "about one semitone"
/// across its travel (V [OM p.18]).
pub(crate) const TUNE_CENTS: f64 = 50.0;

/// The pitch-bend modes' reach on a wheel, in semitones: none for the
/// ribbon (its law is its own, [`ribbon_factor`]), a whole tone, an octave.
pub(crate) const BEND_SEMITONES: [f64; 3] = [0.0, 2.0, 12.0];

/// The ribbon's frequency factor for a travel `r` (−1..1, whole ribbon
/// lengths from where it was first touched): `1 + r`, an offset in linear
/// frequency. Inferred from two documented facts rather than read off a
/// page (V-derived): the VCO is linear in volts and the ribbon "tunes the
/// entire keyboard" from its held reference [SM 42; ADJ p.27], and an
/// offset in linear frequency gives exactly the manual's asymmetry, about
/// an octave up across the ribbon and "much greater" down, the top key into
/// the sub-audio [OM p.18]. Held above 1/64 so a pitch never reaches zero.
#[must_use]
pub(crate) fn ribbon_factor(r: f64) -> f64 {
    (1.0 + r).max(1.0 / 64.0)
}

/// The sub oscillator's vibrato at full lever, either way, in semitones,
/// square law so the bottom of the lever is fine (E).
#[must_use]
pub(crate) fn vibrato_semitones(k: f64) -> f64 {
    k * k
}

// ── Filters ──

/// The lowest and highest a filter lever reaches at the reference note, in
/// hertz: ten octaves (E: the span is not documented; it covers the audio
/// band).
pub(crate) const CUTOFF_LOW_HZ: f64 = 20.0;
pub(crate) const CUTOFF_OCTAVES: f64 = 10.0;

/// The note at which a filter lever's corner is the lever's own: middle C
/// at 8'. Both filters follow the key and the footage one to one (V: [ADJ
/// pp.9-11] calibrates their tracking with the VCO).
pub(crate) const CUTOFF_REFERENCE_NOTE: f64 = 60.0;

/// A filter lever's corner at the reference note.
#[must_use]
pub(crate) fn cutoff_hz(k: f64) -> f64 {
    CUTOFF_LOW_HZ * (CUTOFF_OCTAVES * k.clamp(0.0, 1.0)).exp2()
}

/// A resonance lever's Q at the bottom and the top of its travel. The top is
/// capped: a 1.2 MΩ resistor across the damping cells keeps the filter from
/// ever oscillating (topology V [JH]; the numbers E).
pub(crate) const RESONANCE_Q_LOW: f64 = 0.5;
pub(crate) const RESONANCE_Q_HIGH: f64 = 6.0;

/// A resonance lever's Q, evenly in ratio between its ends.
#[must_use]
pub(crate) fn resonance_q(k: f64) -> f64 {
    geometric(RESONANCE_Q_LOW, RESONANCE_Q_HIGH, k)
}

/// The master RESONANCE lever's reach on each resonance lever, either way,
/// in lever travel (E).
pub(crate) const MASTER_RESONANCE_REACH: f64 = 0.3;

/// The master BRILLIANCE lever's reach on every corner, either way, in
/// octaves (E).
pub(crate) const MASTER_BRILLIANCE_OCTAVES: f64 = 2.0;

/// How far the VCF envelope's IL and AL levers move the low-pass at full,
/// in octaves: IL starts it up to five below the lever, AL lifts its peak
/// up to five above (behaviour V [OM pp.24-25]; the ±5 "V" and one octave a
/// volt E [GX]).
pub(crate) const ENV_OCTAVES: f64 = 5.0;

/// The high-pass moves half the octaves the low-pass does under the same
/// envelope (E [GX]).
pub(crate) const HPF_ENV_SHARE: f64 = 0.5;

/// Velocity's and pressure's reach on the corners at full TOUCH levers, in
/// octaves (E).
pub(crate) const TOUCH_OCTAVES: f64 = 3.0;

/// The sub oscillator's reach on the corners at full VCF lever, either way,
/// in octaves (E).
pub(crate) const SUB_VCF_OCTAVES: f64 = 2.0;

/// The ring modulator's speed envelope's reach at full DEPTH, in octaves
/// above the SPEED lever (E).
pub(crate) const RING_DEPTH_OCTAVES: f64 = 3.0;

/// Aftertouch's reach on the sub oscillator's speed at full AFTER SPEED, in
/// octaves (E).
pub(crate) const AFTER_SPEED_OCTAVES: f64 = 2.0;

// ── Keyboard scaling ──

/// The middle of the 61 keys (C2 to C7), where keyboard scaling is zero;
/// the scaling reaches its full amount thirty keys either side, at the ends
/// (V: the levers scale away from mid-keyboard [OM p.13]; the exact anchor
/// keys in [ADJ p.27] read ±2.76 V at C2 and C#5, and the reach below is E).
pub(crate) const SCALE_PIVOT: f64 = 66.0;
pub(crate) const SCALE_SPAN: f64 = 30.0;

/// Keyboard brilliance at full lever at an end, in octaves (E).
pub(crate) const SCALE_OCTAVES: f64 = 1.0;

/// Keyboard level at full lever at an end, in decibels (E).
pub(crate) const SCALE_DB: f64 = 6.0;

/// How far `note` is from the pivot toward the end on its side, 0..1, and
/// which side: `(low, high)` with one of them zero.
#[must_use]
pub(crate) fn scale_reach(note: f64) -> (f64, f64) {
    let along = ((note - SCALE_PIVOT) / SCALE_SPAN).clamp(-1.0, 1.0);
    if along < 0.0 {
        (-along, 0.0)
    } else {
        (0.0, along)
    }
}

// ── Levels ──

/// AFTER LEVEL's lift at full lever and full pressure (E: +6 dB).
pub(crate) const AFTER_LEVEL_GAIN: f64 = 1.0;

/// INITIAL LEVEL: at 0 every strike plays at the lever's level; at full the
/// level follows velocity squared (E).
#[must_use]
pub(crate) fn initial_level(k: f64, velocity: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    1.0 - k + k * velocity * velocity
}

/// The MIX lever's two gains: the centre plays both channels fully, each
/// end only its own (control V [OM p.12]; the law E).
#[must_use]
pub(crate) fn mix_gains(k: f64) -> [f64; 2] {
    let k = k.clamp(0.0, 1.0);
    [(2.0 * (1.0 - k)).min(1.0), (2.0 * k).min(1.0)]
}

// ── Pulse width ──

/// The pulse's duty: 50 % at the bottom of PW, 90 % at the top (V [OM]).
pub(crate) const PW_LOW: f64 = 0.5;
pub(crate) const PW_HIGH: f64 = 0.9;

/// The duty for the PW lever, the PWM lever and the channel's PWM
/// oscillator (−1..1): PWM swings the duty over up to the whole 50-90 %
/// travel above where PW puts it, held inside the travel (E: the depth).
#[must_use]
pub(crate) fn duty(pw: f64, pwm: f64, lfo: f64) -> f64 {
    let base = PW_LOW + (PW_HIGH - PW_LOW) * pw.clamp(0.0, 1.0);
    let swing = (PW_HIGH - PW_LOW) * pwm.clamp(0.0, 1.0) * 0.5 * (1.0 + lfo);
    (base + swing).clamp(PW_LOW, PW_HIGH)
}
