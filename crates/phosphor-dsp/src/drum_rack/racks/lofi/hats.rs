//! The hats and the shaker: closed hats from a crushed tick at the bottom
//! of the run to a softly struck one that takes its time closing, then two
//! open hats — one whose plates chatter and one let ring — and a shaker.
//!
//! What sets one apart from another is what the metal is — square
//! oscillators, ring-modulated air, an FM pair, noise thrown about by FM,
//! a comb, a bank of plate modes — not one noise at several filters.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{after, trim, unit_area, Sound};

#[rustfmt::skip]
pub(super) const HATS: [Sound; 11] = [
    Sound { name: "crushed", play: crushed, drive: 0.57, length: 0.061 },
    Sound { name: "gated-dust", play: gated_dust, drive: 1.39, length: 0.071 },
    Sound { name: "tick-thump", play: tick_thump, drive: 1.02, length: 0.076 },
    Sound { name: "record-hat", play: record_hat, drive: 0.54, length: 0.089 },
    Sound { name: "worn", play: worn, drive: 1.22, length: 0.116 },
    Sound { name: "noise-fm", play: noise_fm, drive: 0.62, length: 0.117 },
    Sound { name: "over-bass", play: over_bass, drive: 0.42, length: 0.146 },
    Sound { name: "airy", play: airy, drive: 1.08, length: 0.15 },
    Sound { name: "dark-plate", play: dark_plate, drive: 7.25, length: 0.163 },
    Sound { name: "loose-comb", play: loose_comb, drive: 1.04, length: 0.18 },
    Sound { name: "soft-fm", play: soft_fm, drive: 1.31, length: 0.225 },
];

#[rustfmt::skip]
pub(super) const OPEN: [Sound; 2] = [
    Sound { name: "chatter", play: chatter, drive: 1.21, length: 0.305 },
    Sound { name: "worn-open", play: worn_open, drive: 1.36, length: 0.769 },
];

#[rustfmt::skip]
pub(super) const SHAKERS: [Sound; 1] = [
    Sound { name: "beads", play: beads, drive: 0.81, length: 0.149 },
];

// Each layer's own noise, by tag. A tag's number is what its noise is, so
// these numbers stay as they are whatever the names.
const METAL: u64 = 121;
const SIZZLE: u64 = 122;
const GRAIN: u64 = 123;
const PLATE: u64 = 221;
const BLEED: u64 = 222;
const STRIKE: u64 = 223;
const BODY: u64 = 261;
const AIR: u64 = 262;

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
        st.s[0] = (st.noise(PLATE) * STEPS).round() / STEPS;
    }
    let held = st.s[0] * rise(t, 0.0003) * fall(t, 0.11);
    let once = st.band[0].hp(held);
    let thud = st.sine(0, 60.0, fs) * rise(t, 0.01) * fall(t, 0.06);
    let air = st.band[2].hp(st.noise(PLATE ^ 1)) * fall(t, 0.08);
    (st.band[1].lp(once) + air * 0.5 + thud * 0.08) * trim(t, 0.055, 0.008)
}

/// A hat cut short by the sampler's gate: noise in a band at 3.8 kHz, and
/// under it two notes of whatever chord was ringing on the record, at 295
/// and 390 Hz, arriving 25 ms in — all closed at 70 ms.
fn gated_dust(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_800.0, 0.8, fs);
        st.band[1].set(18_000.0, 0.707, fs);
    }
    let hat = st.band[0].bp(st.noise(BODY)) * rise(t, 0.0004) * (0.6 * (-t / 0.005).exp() + 0.4 * fall(t, 0.11));
    let chord = (st.sine(0, 295.0, fs) + st.sine(1, 390.0, fs) * 0.6) * rise(t, 0.025);
    (st.band[1].lp(hat) * 1.5 + chord * 0.012) * trim(t, 0.065, 0.008)
}

/// Six square waves at a cheap cymbal's inharmonic ratios, which is the
/// metal of a drum machine's hat, high-passed into a band at 5.7 kHz and
/// rolled off at 9 — and under it, at −30 dB, the low thump of the record
/// the hat was sampled from.
fn tick_thump(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const SQUARES: [f64; 6] = [317.0, 449.0, 571.0, 693.0, 821.0, 1_013.0];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(5_700.0, 1.0, fs);
        st.band[2].set(9_000.0, 0.707, fs);
    }
    let mut metal = 0.0;
    for (k, &hz) in SQUARES.iter().enumerate() {
        metal += if st.ramp(k, hz, fs) < 0.5 { 1.0 } else { -1.0 };
    }
    let high = st.band[0].hp(metal);
    let metal = st.band[1].bp(high) * rise(t, 0.0003) * (0.7 * (-t / 0.004).exp() + 0.3 * fall(t, 0.09));
    let thump = (st.sine(6, 82.0, fs) + st.sine(7, 50.0, fs)) * rise(t, 0.003) * fall(t, 0.12);
    st.band[2].lp(metal) * 0.9 + thump * 0.027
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
    let hat = st.band[0].bp(st.noise(PLATE)) * rise(t, 0.0004) * fall(t, 0.2);
    let mids = st.band[1].bp(st.noise(BLEED)) * fall(t, 0.2);
    let swell = (st.sine(0, 75.0, fs) * 0.6 + st.sine(1, 50.0, fs) * 0.4) * rise(t, 0.06);
    let x = st.band[2].lp(hat * 3.0 + mids * 5.0) + swell * 0.14;
    x * trim(t, 0.08, 0.01)
}

/// Air with a ring in it: noise ring-modulated by a 3.3 kHz sine, which
/// splits it into two sidebands either side, plus the plain noise, through
/// a band at 6.5 kHz and the tape's roll-off at 10.
fn worn(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_500.0, 0.9, fs);
        st.band[1].set(10_000.0, 0.707, fs);
        st.band[2].set(2_500.0, 0.707, fs);
    }
    let n = st.noise(METAL);
    let ring = n * st.sine(0, 3_300.0, fs);
    let x = (ring + 0.6 * n) * rise(t, 0.0004) * fall(t, 0.11);
    let high = st.band[2].hp(x);
    let ring = st.band[0].bp(high);
    st.band[1].lp(ring)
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
    let throw = 2_000.0 * st.noise(PLATE);
    let y = st.sine(0, 5_600.0 + throw, fs) * rise(t, 0.0003) * fall(t, 0.12);
    let high = st.band[0].hp(y + 0.5 * st.noise(PLATE ^ 1) * fall(t, 0.08));
    st.band[1].lp(high)
}

/// A hat played over a bass note: an FM metal — a 6.5 kHz carrier under a
/// modulator 1.83 times it — and the note it was sampled with, a triangle at
/// 190 Hz fading beside it.
fn over_bass(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_000.0, 0.707, fs);
        st.band[1].set(2_000.0, 0.8, fs);
        st.band[2].set(9_000.0, 0.707, fs);
        st.band[3].set(700.0, 1.0, fs);
    }
    let modulator = st.sine(1, 6_500.0 * 1.83, fs) * (1.5 + 1.5 * (-t / 0.02).exp());
    let p = st.ramp(0, 6_500.0, fs);
    let metal = (std::f64::consts::TAU * p + modulator).sin() * rise(t, 0.003) * fall(t, 0.15);
    let n = st.noise(BODY) * fall(t, 0.1);
    let mid = st.band[1].bp(n) * 3.0;
    let low = st.band[3].bp(n) * 1.5;
    let q = st.ramp(2, 190.0, fs);
    let note = (4.0 * (q - 0.5).abs() - 1.0) * fall(t, 0.16);
    let high = st.band[0].hp(metal + mid);
    st.band[2].lp(high) + low + note * 0.6
}

/// Mostly the air over a hat: noise tilted up and high-passed at 5 kHz,
/// struck and then breathing out for a fifth of a second, over a little of
/// the hat's body at 2.5 kHz and the faint thud of the record under it.
fn airy(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.707, fs);
        st.band[1].set(2_500.0, 1.0, fs);
        st.band[2].set(10_000.0, 0.707, fs);
    }
    let env = 0.6 * (-t / 0.008).exp() + 0.4 * fall(t, 0.22);
    let air = st.band[0].hp(st.tilted(AIR)) * env * rise(t, 0.0003);
    let body = st.band[1].bp(st.noise(BODY)) * fall(t, 0.08);
    let thud = st.sine(0, 45.0, fs) * rise(t, 0.01) * fall(t, 0.15);
    st.band[2].lp(air * 0.6 + body * 1.5) + thud * 0.03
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
    let air = st.band[0].bp(st.noise(PLATE)) * rise(t, 0.015) * fall(t, 0.15);
    let low = st.band[1].hp(plates);
    let clang = st.band[3].bp(st.noise(BLEED)) * rise(t, 0.008) * fall(t, 0.1);
    st.band[2].lp(low * 2.0 + air * 0.12 + clang * 0.3)
}

/// Noise through a short comb — the hat's metal as a row of resonances
/// 4.8 kHz apart — struck twice: a chick that is over in 10 ms and the
/// loose plates sizzling on for a quarter second.
fn loose_comb(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_500.0, 0.707, fs);
        st.band[1].set(9_500.0, 0.707, fs);
        // s[0]: the comb's last output.
    }
    let n = st.noise(METAL) * (0.7 * (-t / 0.004).exp() + 0.3 * fall(t, 0.23)) * rise(t, 0.0003);
    let ago = fs / 4_800.0;
    let y = n + 0.55 * st.s[0];
    st.s[0] = st.delay(y, ago);
    let high = st.band[0].hp(y);
    st.band[1].lp(high)
}

/// A softly struck hat: an FM pair at an inharmonic ratio — a 4.1 kHz
/// carrier under a modulator 1.41 times it — whose index falls as the hat
/// settles, swelling in over 10 ms rather than snapping and closing in two
/// stages, with a little air over it and nothing past 9 kHz.
fn soft_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(9_000.0, 0.707, fs);
        st.band[1].set(1_800.0, 0.707, fs);
        st.band[2].set(5_500.0, 1.0, fs);
    }
    let index = 2.0 + 2.0 * (-t / 0.03).exp();
    let modulator = st.sine(1, 4_100.0 * 1.41, fs) * index;
    let p = st.ramp(0, 4_100.0, fs);
    let fm = (std::f64::consts::TAU * p + modulator).sin();
    let air = st.band[2].bp(st.noise(SIZZLE));
    let env = rise(t, 0.01) * (0.65 * fall(t, 0.09) + 0.35 * fall(t, 0.25));
    let high = st.band[1].hp((fm * 0.6 + air * 0.9) * env);
    st.band[0].lp(high)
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
    let n = st.noise(PLATE) * rise(t, 0.012) * fall(t, 0.3) * touch;
    let metal = st.band[0].bp(n) + st.band[2].bp(n) * 0.5;
    let ring = st.band[1].bp(st.noise(BLEED)) * fall(t, 0.12);
    metal * 1.4 + ring * 0.6
}

/// A hat let ring: sixteen inharmonic plate modes from 3 to 15 kHz, struck
/// by a short burst and ringing for over half a second, a few lower modes of
/// the bell under them, and the sizzle of the plates' edges.
fn worn_open(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BELL: [f64; 3] = [512.0, 1_130.0, 1_490.0];
    let st = &mut v.studio;
    if st.n == 0 {
        for k in 0..16 {
            // A spread with no two modes in simple ratio: the golden ratio's
            // steps folded into 3 to 15 kHz.
            let x = (k as f64 * 0.618_034).fract();
            let hz = 3_000.0 * 5.0f64.powf(x);
            v.bank.set(k, hz, 0.35 + 0.2 * x, unit_area(0.0005, fs), 1.0 - 0.4 * x, 0.0, fs);
        }
        for (k, &hz) in BELL.iter().enumerate() {
            v.bank.set(16 + k, hz, 0.18, unit_area(0.0005, fs), 0.5, 0.0, fs);
        }
        st.band[0].set(7_500.0, 0.8, fs);
        st.band[1].set(14_000.0, 0.707, fs);
        st.band[2].set(300.0, 0.707, fs);
    }
    let strike = st.noise(METAL) * (-t / 0.0015).exp();
    let (plates, _) = v.bank.tick(strike);
    let st = &mut v.studio;
    let sizzle = st.band[0].bp(st.noise(SIZZLE)) * rise(t, 0.002) * fall(t, 0.78);
    let high = st.band[2].hp(plates * 0.05 + sizzle * 0.8);
    st.band[1].lp(high) + strike * 0.4
}

/// A shaker of beads: each sample, a bead may land — often on the stroke,
/// rarely as they settle — and every one is a tick of its own size, through
/// a band at 9 kHz. The beads, not a noise envelope, are what is heard.
fn beads(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.707, fs);
        st.band[1].set(9_000.0, 1.0, fs);
        st.band[2].set(15_000.0, 0.707, fs);
    }
    // The stroke, and the beads settling after it: the motion sets how many
    // land and how hard.
    let stroke = rise(t, 0.003) * fall(t, 0.05);
    let settle = 0.3 * after(t, 0.02, 0.22);
    let bead = st.grain(GRAIN, 20_000.0, stroke + settle, fs);
    let high = st.band[0].hp(bead);
    let ring = st.band[1].bp(high);
    st.band[2].lp(ring) * 3.0
}
