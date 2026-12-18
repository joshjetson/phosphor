//! Paper Room's hats: a gated dusty one, a hat over a bass note, and a long
//! airy one.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{trim, Sound};

#[rustfmt::skip]
pub(super) const HATS: [Sound; 3] = [
    Sound { name: "gated-dust", play: gated_dust, drive: 1.38, length: 0.071 },
    Sound { name: "over-bass", play: over_bass, drive: 0.42, length: 0.146 },
    Sound { name: "airy", play: airy, drive: 1.08, length: 0.15 },
];

const METAL: u64 = 261;
const AIR: u64 = 262;

/// A hat cut short by the sampler's gate: noise in a band at 3.8 kHz, and
/// under it two notes of whatever chord was ringing on the record, at 295
/// and 390 Hz, arriving 25 ms in — all closed at 70 ms.
fn gated_dust(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_800.0, 0.8, fs);
        st.band[1].set(18_000.0, 0.707, fs);
    }
    let hat = st.band[0].bp(st.noise(METAL)) * rise(t, 0.0004) * (0.6 * (-t / 0.005).exp() + 0.4 * fall(t, 0.11));
    let chord = (st.sine(0, 295.0, fs) + st.sine(1, 390.0, fs) * 0.6) * rise(t, 0.025);
    (st.band[1].lp(hat) * 1.5 + chord * 0.012) * trim(t, 0.065, 0.008)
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
    let n = st.noise(METAL) * fall(t, 0.1);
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
    let body = st.band[1].bp(st.noise(METAL)) * fall(t, 0.08);
    let thud = st.sine(0, 45.0, fs) * rise(t, 0.01) * fall(t, 0.15);
    st.band[2].lp(air * 0.6 + body * 1.5) + thud * 0.03
}
