//! Dust Knock's hats: dusty and dark, sampled off records — a crushed tick,
//! a hat with the record's low end under it, a noise-FM hat and a dark
//! plate — and one loose open hat that chatters.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{trim, unit_area, Sound};

#[rustfmt::skip]
pub(super) const HATS: [Sound; 4] = [
    Sound { name: "crushed", play: crushed, drive: 0.57, length: 0.061 },
    Sound { name: "record-hat", play: record_hat, drive: 0.54, length: 0.089 },
    Sound { name: "noise-fm", play: noise_fm, drive: 0.62, length: 0.117 },
    Sound { name: "dark-plate", play: dark_plate, drive: 7.25, length: 0.163 },
];

#[rustfmt::skip]
pub(super) const OPEN: [Sound; 1] = [
    Sound { name: "chatter", play: chatter, drive: 1.21, length: 0.305 },
];

const METAL: u64 = 221;
const BLEED: u64 = 222;
const STRIKE: u64 = 223;

/// A hat through a cheap sampler: noise held for three samples at a time
/// and cut to six bits — the aliasing and the grain are the sound — then
/// high-passed at 4 kHz, with air over it and the faint thud of the record
/// under it, gated at 60 ms.
fn crushed(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const STEPS: f64 = 32.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 0.707, fs);
        st.band[1].set(17_000.0, 0.707, fs);
        st.band[2].set(10_000.0, 0.707, fs);
        // s[0]: the held word.
    }
    if st.n.is_multiple_of(3) {
        st.s[0] = (st.noise(METAL) * STEPS).round() / STEPS;
    }
    let held = st.s[0] * rise(t, 0.0003) * fall(t, 0.11);
    let once = st.band[0].hp(held);
    let thud = st.sine(0, 60.0, fs) * rise(t, 0.01) * fall(t, 0.06);
    let air = st.band[2].hp(st.noise(METAL ^ 1)) * fall(t, 0.08);
    (st.band[1].lp(once) + air * 0.5 + thud * 0.08) * trim(t, 0.055, 0.008)
}

/// A hat as it comes off a record, with whatever else was playing under it:
/// noise around 3 kHz for the hat, a low-mid band and a swell at 50 and
/// 75 Hz for
/// the bass and kick that rode along, all cut off together at 90 ms.
fn record_hat(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.8, fs);
        st.band[1].set(300.0, 1.2, fs);
        st.band[2].set(7_000.0, 0.707, fs);
    }
    let hat = st.band[0].bp(st.noise(METAL)) * rise(t, 0.0004) * fall(t, 0.2);
    let mids = st.band[1].bp(st.noise(BLEED)) * fall(t, 0.2);
    let swell = (st.sine(0, 75.0, fs) * 0.6 + st.sine(1, 50.0, fs) * 0.4) * rise(t, 0.06);
    let x = st.band[2].lp(hat * 3.0 + mids * 5.0) + swell * 0.14;
    x * trim(t, 0.08, 0.01)
}

/// A sine at 5.6 kHz whose pitch the noise throws around by kilohertz — FM
/// by noise, which smears one tone into a band of metal with a ring still
/// in it — over a little plain noise, falling away in 120 ms.
fn noise_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(16_000.0, 0.707, fs);
    }
    let throw = 2_000.0 * st.noise(METAL);
    let y = st.sine(0, 5_600.0 + throw, fs) * rise(t, 0.0003) * fall(t, 0.12);
    let high = st.band[0].hp(y + 0.5 * st.noise(METAL ^ 1) * fall(t, 0.08));
    st.band[1].lp(high)
}

/// A dark, heavy pair of hats: eight plate modes from 900 Hz to 3.5 kHz,
/// struck softly — the stroke swells over 8 ms — and ringing out within a
/// tenth of a second, the plates' clang at 800 Hz under them, a band of air
/// at 4 kHz hanging on over them and nothing past 7.
fn dark_plate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [f64; 8] = [905.0, 1_160.0, 1_490.0, 1_870.0, 2_270.0, 2_560.0, 3_020.0, 3_470.0];
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.02 + 0.01 * (k % 3) as f64, unit_area(0.004, fs), 1.0, 0.0, fs);
        }
        v.studio.band[0].set(4_000.0, 1.0, fs);
        v.studio.band[1].set(600.0, 0.707, fs);
        v.studio.band[2].set(7_000.0, 0.707, fs);
        v.studio.band[3].set(800.0, 1.2, fs);
    }
    let stroke = v.studio.noise(STRIKE) * rise(t, 0.008) * (-t / 0.03).exp();
    let (plates, _) = v.bank.tick(stroke * 0.1);
    let st = &mut v.studio;
    let air = st.band[0].bp(st.noise(METAL)) * rise(t, 0.015) * fall(t, 0.15);
    let low = st.band[1].hp(plates);
    let clang = st.band[3].bp(st.noise(BLEED)) * rise(t, 0.008) * fall(t, 0.1);
    st.band[2].lp(low * 2.0 + air * 0.12 + clang * 0.3)
}

/// A loose hat whose plates chatter against each other: noise opened and
/// closed thirty times a second as they touch, a band at 5 kHz for the
/// metal and one at 300 Hz for the plates' own ring, over a third of a
/// second.
fn chatter(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.7, fs);
        st.band[1].set(300.0, 1.4, fs);
        st.band[2].set(1_800.0, 0.7, fs);
    }
    let touch = 0.55 + 0.45 * st.sine(0, 31.0, fs);
    let n = st.noise(METAL) * rise(t, 0.012) * fall(t, 0.3) * touch;
    let metal = st.band[0].bp(n) + st.band[2].bp(n) * 0.5;
    let ring = st.band[1].bp(st.noise(BLEED)) * fall(t, 0.12);
    metal * 1.4 + ring * 0.6
}
