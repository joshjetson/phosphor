//! The Juno-106's laws: what each slider byte, 0-127, means to the firmware,
//! and what the firmware's numbers mean in seconds and hertz.
//!
//! The firmware keeps its tables in ROM. Those bytes are Roland's, so none
//! are copied here: each table is written as the formula that generates it,
//! taken from the shape of the table in the voice CPU's disassembly
//! (github.com/ErroneousBosh/j106roms, ic29) and from the published
//! measurements of the instrument. Each law says which. **V** marks a number
//! that is verified — the service manual, the firmware or a published
//! measurement of a real unit — and **E** an estimate.
//!
//! Pure functions of a byte, cheap enough to evaluate whenever a slider
//! moves: the engine, the panel's readout and the pictures all read them, so
//! there is one law for each control.

use crate::synth::Fall;

/// The firmware's main loop, which computes every control voltage once a
/// pass: 4.2335 ms, 236.2 times a second, as measured on a unit (**E**).
/// The service manual rounds the loop to 238 Hz; the measurement is what
/// the engine runs.
pub(super) const TICK_SECONDS: f64 = 4.2335e-3;

/// The envelope's full scale: fourteen bits.
pub(super) const ENV_FULL: u16 = 0x3FFF;

/// Straight-line interpolation between integer anchors, rounded.
const fn between(x: i32, (x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> i32 {
    let num = (y1 - y0) * (x - x0);
    let den = x1 - x0;
    // Round half away from zero, for either sign of the slope.
    y0 + (num + if num >= 0 { den / 2 } else { -den / 2 }) / den
}

// ── Envelope ──

/// The attack's step per tick: the envelope climbs by this much each tick,
/// a straight line, until it reaches full scale.
///
/// **V** in shape: 0x4000 at byte 0 (full in one tick), 8192/byte up to
/// byte 63, then straight lines down to 0x15 at byte 127. The anchors past
/// 63 are the measured attack times — 546 ms at 64, 1.36 s at 96, 2.24 s at
/// 112 and 3.31 s at 127 — turned into steps.
#[must_use]
pub(super) const fn attack_step(byte: u8) -> u16 {
    let b = byte as i32;
    let step = match b {
        0 => 0x4000,
        1..=63 => 8192 / b,
        64..=95 => between(b, (64, 127), (96, 51)),
        96..=111 => between(b, (96, 51), (112, 31)),
        _ => between(b, (112, 31), (127, 0x15)),
    };
    step as u16
}

/// Ticks for an attack from nothing to full scale.
#[must_use]
pub(super) const fn attack_ticks(byte: u8) -> u32 {
    (ENV_FULL as u32).div_ceil(attack_step(byte) as u32)
}

/// The multiplier a decay or release applies each tick, out of 65536.
///
/// **V**: the firmware's table runs from 0x1000 in seven straight segments
/// — four steps of 0x2000, one of 0x1000, ten of 0x800, twenty-eight of
/// 0x80, twenty-two of 0xC, fifty-eight of 4 and four of 1 — to 0xFFF4.
#[must_use]
pub(super) const fn decay_multiplier(byte: u8) -> u16 {
    const SEGMENTS: [(u32, u32); 7] = [(4, 0x2000), (1, 0x1000), (10, 0x800), (28, 0x80), (22, 0xC), (58, 4), (4, 1)];
    let mut left = byte as u32;
    let mut m = 0x1000u32;
    let mut i = 0;
    while i < SEGMENTS.len() && left > 0 {
        let (count, step) = SEGMENTS[i];
        let take = if left < count { left } else { count };
        m += take * step;
        left -= take;
        i += 1;
    }
    m as u16
}

/// `x · m / 65536` as the voice CPU works it: the two bytes of each
/// multiplied a byte at a time, three of the four partial products kept and
/// each one's low byte dropped (**V**). The truncation is not a detail: it
/// takes at least one count off every tick, which is why a long release
/// ends in a straight line and reaches nothing in 25.7 s at the top of the
/// slider rather than the minutes the multiplier alone would take.
#[must_use]
pub(super) const fn scale(x: u16, m: u16) -> u16 {
    let (xh, xl) = ((x >> 8) as u32, (x & 0xFF) as u32);
    let (mh, ml) = ((m >> 8) as u32, (m & 0xFF) as u32);
    (xh * mh + ((xh * ml) >> 8) + ((xl * mh) >> 8)) as u16
}

/// The last counts of a fall, which the multiply takes one a tick: with only
/// its low byte left the product loses a count a step. A fifth of a percent
/// of full scale, so a picture ends its fall where they begin.
pub(super) const FALL_TAIL: f64 = 32.0;

/// A decay or release falling `distance` counts with multiplier `m`, as a
/// curve: how many seconds it takes to come within [`FALL_TAIL`] of its
/// target, and the [`Fall`] it takes them on.
///
/// Each tick takes `a·x` off, `a = 1 − m/65536`, and a few counts more that
/// the multiply drops, so the envelope falls as an exponential aimed some
/// counts past its target — fewer as the distance shrinks and the high
/// byte's product with it. Rather than model that, this runs the CPU's own
/// multiply, times it to half way and to the tail, and solves the
/// exponential through both points: the aim past the target, then the
/// rate. For the panel's pictures, never the audio thread: a fall is at
/// most a few thousand steps.
#[must_use]
pub(super) fn fall(m: u16, distance: u16) -> (f64, Fall) {
    let tail = FALL_TAIL as u16;
    if distance <= 2 * tail {
        return (0.0, Fall { constants: 1.0, undershoot: 0.0 });
    }
    let x0 = f64::from(distance);
    let n_half = f64::from(ticks_to_fall(m, distance, distance / 2));
    let n_tail = f64::from(ticks_to_fall(m, distance, tail));
    // The aim past the target, `c`, at which half the drop and all but the
    // tail take the ticks they took: one equation, solved by halving `c`'s
    // range on a log scale, between a straight exponential (c = 0) and a
    // straight line (c far past).
    let mismatch = |c: f64| ((x0 + c) / (x0 / 2.0 + c)).ln() * n_tail - ((x0 + c) / (FALL_TAIL + c)).ln() * n_half;
    let (mut lo, mut hi) = (1e-6f64, 1e9f64);
    for _ in 0..80 {
        let mid = (lo * hi).sqrt();
        if mismatch(mid).signum() == mismatch(lo).signum() { lo = mid } else { hi = mid }
    }
    let past = (lo * hi).sqrt();
    let constants = ((x0 + past) / (FALL_TAIL + past)).ln();
    (n_tail * TICK_SECONDS, Fall { constants, undershoot: past / x0 })
}

/// The sustain level a slider byte holds: the byte as the envelope's top
/// seven bits.
#[must_use]
pub(super) const fn sustain_level(byte: u8) -> u16 {
    (byte as u16) << 7
}

// ── LFO ──

/// The LFO's step per tick: the triangle climbs and falls by this much
/// between 0 and 8192, so the rate comes in whole ticks per ramp.
///
/// **V** to byte 95: 5, 15, 25, 40, 55, 70, 80 and 90 for the first eight
/// bytes, then 10 a byte to 63 and 16 a byte to 95. Past 95 the steps grow
/// to 0x1000 at the top; here they grow by one ratio each, which lands the
/// rates on the measured 8.4 Hz at 96, 14.8 Hz at 112 and 29.5 Hz at 127.
#[must_use]
pub(super) fn lfo_step(byte: u8) -> u16 {
    const FIRST: [u16; 8] = [5, 15, 25, 40, 55, 70, 80, 90];
    let b = u16::from(byte);
    match b {
        0..=7 => FIRST[usize::from(b)],
        8..=63 => 90 + 10 * (b - 7),
        64..=95 => 650 + 16 * (b - 63),
        _ => (1162.0 * (4096.0f64 / 1162.0).powf(f64::from(b - 95) / 32.0)).round() as u16,
    }
}

/// The triangle's full scale either way from the centre.
pub(super) const LFO_FULL: u16 = 8192;

/// Ticks for one ramp, centre to peak, at this rate.
#[must_use]
pub(super) fn lfo_ramp_ticks(byte: u8) -> u32 {
    u32::from(LFO_FULL).div_ceil(u32::from(lfo_step(byte)))
}

/// The LFO's rate: four ramps a cycle. 0.036 Hz at the bottom, 29.5 at the
/// top.
#[must_use]
pub(super) fn lfo_hz(byte: u8) -> f64 {
    1.0 / (4.0 * f64::from(lfo_ramp_ticks(byte)) * TICK_SECONDS)
}

/// How long the LFO stays silent after the first key, and not at all at
/// zero (**V**): the firmware reads the attack table's step and counts it up
/// to 0x4000, one count past the envelope's full scale, so the hold is the
/// same byte's attack or a tick longer.
#[must_use]
pub(super) const fn lfo_hold_ticks(byte: u8) -> u32 {
    if byte == 0 { 0 } else { 0x4000u32.div_ceil(attack_step(byte) as u32) }
}

/// How long the LFO then takes to fade in: one of five times by the top
/// three bits of the byte (**V**, firmware), 0 to 1.08 s.
const LFO_FADE_SECONDS: [f64; 5] = [0.0, 0.27, 0.53, 0.79, 1.08];

#[must_use]
pub(super) fn lfo_fade_ticks(byte: u8) -> u32 {
    (LFO_FADE_SECONDS[usize::from(byte >> 4).min(4)] / TICK_SECONDS).round() as u32
}

/// How far the LFO moves the DCO, 0-253 out of 255 (**V**, firmware): dead
/// for the first three bytes, then one a byte, two a byte past 63 and four
/// past 95. The lever's LFO MOD slider adds through the same table.
#[must_use]
pub(super) const fn lfo_depth(byte: u8) -> u16 {
    let b = byte as u16;
    match b {
        0..=2 => 0,
        3..=63 => b - 2,
        64..=95 => 61 + 2 * (b - 63),
        _ => 125 + 4 * (b - 95),
    }
}

/// Vibrato at full depth, semitones either way (**E**).
pub(super) const DCO_LFO_SEMITONES: f64 = 4.0;

// ── VCF ──

/// The cutoff CV's counts per octave (**V**, service manual: 248 Hz at CV
/// 6272, and full keyboard follow moves it an octave per octave).
pub(super) const CV_PER_OCTAVE: f64 = 1143.0;
/// The service manual's test point: CV 6272, slider byte 49, at 248 Hz.
const ANCHOR_CV: f64 = 6272.0;
const ANCHOR_HZ: f64 = 248.0;
/// Where the top of the sweep bends away from the straight exponential.
/// Fitted to the published measurements of a unit: 28 kHz at byte 112 and
/// about 50 kHz at the top, where a straight line would give 33 and 106.
const CEILING_HZ: f64 = 56_800.0;

/// The cutoff CV's full scale.
pub(super) const CV_FULL: i32 = 0x3FFF;

/// The VCF's corner for a cutoff CV, 0-0x3FFF.
///
/// An exponential through the service manual's anchor at its counts per
/// octave, its top rounded off so it meets the measured ceiling. The bottom
/// needs nothing: the same exponential lands within 4% of the measured
/// 5.7 Hz at byte 0 and 19.7 Hz at 16, which is as close as those
/// measurements are to each other's units. Checked against all nine
/// published points (KR-106's documentation, as numbers, not its table).
#[must_use]
pub(super) fn cutoff_hz(cv: i32) -> f64 {
    let body = ANCHOR_HZ * ((f64::from(cv) - ANCHOR_CV) / CV_PER_OCTAVE).exp2();
    body / (1.0 + (body / CEILING_HZ).powi(2)).sqrt()
}

/// How far the VCF's LFO slider at the top moves the cutoff, in CV counts:
/// three and a half octaves either way (**V**, firmware arithmetic).
pub(super) const VCF_LFO_FULL_CV: f64 = 3.5 * CV_PER_OCTAVE;

/// How far the bender's VCF slider at the top moves the cutoff, in CV
/// counts, with the lever at its end: 3.6 octaves (**V**).
pub(super) const VCF_BEND_FULL_CV: f64 = 3.6 * CV_PER_OCTAVE;

// ── Portamento ──

/// The portamento's step per tick in 1/256 of a semitone: a glide at a
/// constant number of semitones a second (**V** in shape, **E** in scale).
/// 0 is no glide at all; then 255 falling 8 a byte to 63 at byte 25, 2 a
/// byte to 19 at byte 47, and a tail falling by one ratio to 1 at the top.
#[must_use]
pub(super) fn portamento_step(byte: u8) -> u16 {
    let b = u16::from(byte);
    match b {
        0 => 0,
        1..=25 => 255 - 8 * (b - 1),
        26..=47 => 63 - 2 * (b - 25),
        _ => (18.0 * (1.0f64 / 18.0).powf(f64::from(b - 48) / 79.0)).round() as u16,
    }
}

// ── Levels ──

/// The pulse width the PWM slider sets: square at the bottom, 95% at byte
/// 105, which is where the slider's converter tops out on the instrument
/// (**E**: the bank's largest PWM byte is 105).
#[must_use]
pub(super) fn pwm_depth(byte: u8) -> f64 {
    (f64::from(byte) / 105.0).min(1.0)
}

/// The widest the pulse goes from square, at full PWM.
pub(super) const PW_SWING: f64 = 0.45;

/// The sub-oscillator's level for a slider byte: measured on one unit at
/// the eleven marks of the slider (**E**), in decibels, joined by straight
/// lines; zero is off, as there is no sub switch.
#[must_use]
pub(super) fn sub_gain(byte: u8) -> f64 {
    const MARKS_DB: [f64; 11] = [-56.0, -38.0, -19.0, -13.0, -9.5, -6.9, -5.1, -3.5, -2.1, -0.8, 0.0];
    if byte == 0 {
        return 0.0;
    }
    let x = f64::from(byte) / 12.7;
    let i = (x as usize).min(9);
    let db = MARKS_DB[i] + (x - i as f64) * (MARKS_DB[i + 1] - MARKS_DB[i]);
    10f64.powf(db / 20.0)
}

/// The noise level for a slider byte: nothing below about 6% of the travel,
/// a soft knee, then close to a straight line (**E**, from a simulation of
/// the circuit).
#[must_use]
pub(super) fn noise_gain(byte: u8) -> f64 {
    const KNEE: f64 = 0.06;
    const SOFTNESS: f64 = 0.03;
    let ramp = |x: f64| ((x - KNEE).hypot(SOFTNESS) + (x - KNEE)) / 2.0;
    ramp(f64::from(byte) / 127.0) / ramp(1.0)
}

/// The VCA level slider: ten decibels either way of 0 dB at byte 64, even
/// in decibels (**E**: one unit measured −9.8 and +9.9 at the ends).
#[must_use]
pub(super) fn level_gain(byte: u8) -> f64 {
    let b = f64::from(byte);
    let db = if b < 64.0 { (b - 64.0) / 64.0 * 10.0 } else { (b - 64.0) / 63.0 * 10.0 };
    10f64.powf(db / 20.0)
}

// ── Readouts ──

/// Ticks for the CPU's multiply to take `from` down to `floor` or below.
/// Not for the audio thread — up to about six thousand steps — and it does
/// not need to be: the tick runs the multiply itself.
fn ticks_to_fall(m: u16, from: u16, floor: u16) -> u32 {
    let (mut x, mut ticks) = (from, 0u32);
    while x > floor {
        x = scale(x, m);
        ticks += 1;
    }
    ticks
}

/// A decay or release's time to fall 60 dB on this byte, from full scale:
/// the number the panel shows.
#[must_use]
pub(super) fn fall_seconds(byte: u8) -> f64 {
    f64::from(ticks_to_fall(decay_multiplier(byte), ENV_FULL, ENV_FULL / 1000)) * TICK_SECONDS
}

/// An attack's time on this byte, in seconds: the whole ticks the CPU takes
/// to reach full scale, which is what the measurements time.
#[must_use]
pub(super) fn attack_seconds(byte: u8) -> f64 {
    f64::from(attack_ticks(byte)) * TICK_SECONDS
}

/// The attack's straight line, full scale over the step, in seconds: what a
/// picture draws. The CPU cuts its last tick short at full scale, so this is
/// up to a tick under [`attack_seconds`].
#[must_use]
pub(super) fn attack_line_seconds(byte: u8) -> f64 {
    f64::from(ENV_FULL) / f64::from(attack_step(byte)) * TICK_SECONDS
}
