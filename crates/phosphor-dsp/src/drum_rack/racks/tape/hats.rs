//! Late Night Tape's hats and its shaker: closed hats from a tight tick with
//! a record's thump under it to a loose one, an open hat, and a shaker.
//!
//! What sets one apart from another is what the metal is — square
//! oscillators, ring-modulated air, an FM pair, a comb — not one noise at
//! several filters.

use super::super::super::*;
use super::stage::{after, unit_area, Sound};
use super::super::shapes::{fall, rise};

#[rustfmt::skip]
pub(super) const HATS: [Sound; 4] = [
    Sound { name: "tick-thump", play: tick_thump, drive: 1.02, length: 0.076 },
    Sound { name: "worn", play: worn, drive: 1.22, length: 0.116 },
    Sound { name: "soft-fm", play: soft_fm, drive: 1.31, length: 0.225 },
    Sound { name: "loose-comb", play: loose_comb, drive: 1.04, length: 0.18 },
];

#[rustfmt::skip]
pub(super) const OPEN: [Sound; 1] = [
    Sound { name: "worn-open", play: worn_open, drive: 1.36, length: 0.769 },
];

#[rustfmt::skip]
pub(super) const SHAKERS: [Sound; 1] = [
    Sound { name: "beads", play: beads, drive: 0.81, length: 0.149 },
];

const METAL: u64 = 121;
const SIZZLE: u64 = 122;
const GRAIN: u64 = 123;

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
