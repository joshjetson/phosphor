//! The triangles, seven keys: a tick under a muting hand at the bottom, a
//! big triangle swinging on its string and left to ring at the top. They
//! are one triangle — any of them cuts a ringing one, as a hand would.
//!
//! What separates one triangle from another here is how it is struck and
//! what rings: a stick on a held bar, a pinged resonance gliding onto its
//! pitch, a small bar heard as an FM bell, a soft beater brushing it, a hard
//! one on a bent rod's dense modes, a big bar whose low partials feed its
//! high ones, and one that swings as it rings. Many of the era's triangles
//! were trimmed in the sampler, and the shorter ones here end that way.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim, unit_area};
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 7] = [
    Sound { name: "muted-tick", play: muted_tick, drive: 1.6, length: 0.043 },
    Sound { name: "pin", play: pin, drive: 0.15, length: 0.06 },
    Sound { name: "small-bar", play: small_bar, drive: 0.9, length: 0.07 },
    Sound { name: "soft-beater", play: soft_beater, drive: 1.8, length: 0.245 },
    Sound { name: "bent-rod", play: bent_rod, drive: 0.5, length: 0.34 },
    Sound { name: "big-bar", play: big_bar, drive: 0.4, length: 1.0 },
    Sound { name: "swinging", play: swinging, drive: 1.0, length: 2.0 },
];

const CLICK: u64 = 81;
const TIP: u64 = 82;
const BRUSH: u64 = 83;

/// A stick on a triangle the other hand is holding: eight modes from 7 to
/// 16 kHz struck by an impulse and damped to nothing in 30 ms, the stick's
/// own click above them.
fn muted_tick(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [f64; 8] = [7_310.0, 8_870.0, 10_420.0, 11_650.0, 12_980.0, 13_870.0, 15_120.0, 16_300.0];
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.03 - 0.0015 * k as f64, 1.0, 1.0 / (1.0 + 0.1 * k as f64), 0.0, fs);
            v.bank.strike(k, 1.0);
        }
        v.studio.band[0].set(9_000.0, 0.707, fs);
    }
    let (bar, _) = v.bank.tick(0.0);
    let st = &mut v.studio;
    let click = st.band[0].hp(st.noise(CLICK)) * (-t / 0.0006).exp();
    (bar * 0.25 + click * 0.3) * trim(t, 0.035, 0.012)
}

/// A pin of metal: a millisecond of noise pinging a two-pole resonance so
/// narrow it rings for tens of milliseconds, its pitch falling from 15 kHz
/// onto 12.8 kHz as the strike leaves it — a filter struck rather than a
/// bar, the strike's own hiss standing above the ring, trimmed at 50 ms.
fn pin(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(8_000.0, 0.707, fs);
    }
    let n = st.band[0].hp(st.noise(TIP)) * rise(t, 0.0002) * fall(t, 0.002);
    let hz = 12_800.0 + 2_200.0 * (-t / 0.004).exp();
    let ring = st.sweep[0].bandpass(n, hz.min(fs * 0.45), 300.0, fs);
    (ring * 2.0 + n * 0.8) * trim(t, 0.05, 0.03)
}

/// A small bar heard as an FM bell: a 5.5 kHz carrier whose phase a partner
/// at 1.47 times its pitch swings hard at the strike and hardly at all a few
/// milliseconds later, so the inharmonic sidebands are the strike and the
/// ring is nearly pure, over a stick's tick.
fn small_bar(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PITCH: f64 = 5_500.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_000.0, 0.707, fs);
    }
    let index = 0.8 + 2.5 * (-t / 0.006).exp();
    let modulator = st.sine(1, PITCH * 1.47, fs) * index;
    let p = st.ramp(0, PITCH, fs);
    let bell = (std::f64::consts::TAU * p + modulator).sin() * rise(t, 0.0003) * fall(t, 0.07);
    let tick = st.band[0].hp(st.noise(CLICK)) * (-t / 0.0012).exp();
    (bell * 0.5 + tick * 1.2) * trim(t, 0.06, 0.06)
}

/// A soft beater brushed across the bar rather than struck: noise swelling
/// in over 15 ms drives four modes around 13 kHz, so the triangle blooms
/// instead of clicking, and is cut a quarter of a second on.
fn soft_beater(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64); 4] = [(13_310.0, 1.0), (12_620.0, 0.5), (14_480.0, 0.4), (11_400.0, 0.25)];
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.2, 1.0, gain, 0.0, fs);
        }
        v.studio.band[0].set(6_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let brush = st.band[0].hp(st.noise(BRUSH)) * rise(t, 0.015) * fall(t, 0.04);
    let (bar, _) = v.bank.tick(brush);
    (bar * 0.04 + brush * 0.4) * trim(t, 0.2, 0.06)
}

/// A hard beater on a bent rod: sixteen modes in close pairs from 8 to
/// 16 kHz, the bends having split each mode in two, so the ring beats as it
/// fades — struck with an impulse, a metal beater's touch.
fn bent_rod(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const CENTRES: [f64; 8] = [8_140.0, 9_320.0, 10_330.0, 11_490.0, 12_120.0, 13_350.0, 14_710.0, 15_880.0];
    if v.studio.n == 0 {
        for (k, &hz) in CENTRES.iter().enumerate() {
            let gain = if (11_000.0..12_000.0).contains(&hz) { 1.6 } else { 0.8 };
            let ring = 0.3 - 0.012 * k as f64;
            v.bank.set(2 * k, hz, ring, 1.0, gain, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0027, ring * 0.9, 1.0, gain * 0.8, 0.0, fs);
        }
        for k in 0..2 * CENTRES.len() {
            v.bank.strike(k, 1.0);
        }
    }
    let (rod, _) = v.bank.tick(0.0);
    rod * 0.1 * trim(t, 0.3, 0.08)
}

/// A big triangle: a near-harmonic set of partials from 1.2 kHz and a
/// cluster around 8 kHz that rings longest, the low ones handing their
/// energy up the bank to the high ones as the bar settles — struck with a
/// short metal beater, and cut at a second.
fn big_bar(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    // (Hz, −20 dB ring, gain)
    const MODES: [(f64, f64, f64); 10] = [
        (1_186.0, 0.6, 0.15),
        (2_391.0, 0.8, 0.5),
        (3_570.0, 0.85, 0.9),
        (4_783.0, 0.8, 0.8),
        (5_940.0, 0.5, 0.4),
        (7_935.0, 0.75, 1.5),
        (8_191.0, 0.85, 1.6),
        (9_470.0, 0.15, 0.8),
        (11_020.0, 0.12, 0.7),
        (12_860.0, 0.1, 0.6),
    ];
    const BEAT: f64 = 0.00008;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(BEAT, fs), gain, 0.0, fs);
        }
        v.bank.couple(5, 0.15);
    }
    let (bar, _) = v.bank.tick(pulse(t, BEAT));
    bar * 0.4 * trim(t, 0.85, 0.2)
}

/// A big triangle on its string, swinging after the hit: twelve modes in
/// beating pairs, the low ones ringing for two seconds and the bright top
/// ones for well under one, the hard beater's click on top, and the whole
/// ring rising and falling four times a second as the triangle turns toward
/// the microphone and away. Cut where the sample ended.
fn swinging(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const CENTRES: [(f64, f64); 6] =
        [(1_560.0, 0.3), (3_140.0, 0.6), (4_710.0, 0.6), (7_763.0, 1.0), (10_380.0, 1.3), (12_940.0, 1.2)];
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in CENTRES.iter().enumerate() {
            let ring = if hz > 10_000.0 { 0.6 } else { 1.5 - 0.1 * k as f64 };
            v.bank.set(2 * k, hz, ring, 1.0, gain, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0011, ring, 1.0, gain * 0.7, 0.0, fs);
        }
        for k in 0..2 * CENTRES.len() {
            v.bank.strike(k, 1.0);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
    }
    let (bar, _) = v.bank.tick(0.0);
    let st = &mut v.studio;
    let swing = 1.0 - 0.25 * (1.0 - (std::f64::consts::TAU * 4.0 * t).cos()) * 0.5 * (1.0 - (-t / 0.3).exp());
    let click = st.band[0].hp(st.noise(CLICK)) * (-t / 0.0005).exp();
    (bar * 0.12 * swing + click * 0.5) * trim(t, 1.9, 0.4)
}
