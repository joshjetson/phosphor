//! Late Night Tape's kicks, from C2: round and deep, their tops taken off
//! by the tape — a felt-beaten kick at the bottom and a boom at the top.
//!
//! The lo-fi library's largest kick character, a short round sub, is not
//! here: measured, it is one of Platinum Era's kicks, and the kit plays its
//! own characters rather than another kit's twice.

use super::super::super::*;
use super::super::acoustic::RETUNE_INTERVAL;
use super::super::lofi::wow;
use super::stage::{lean, pulse, trim, unit_area, warm, Glide, Sound};
use super::super::shapes::{fall, rise};

#[rustfmt::skip]
pub(super) const KICKS: [Sound; 3] = [
    Sound { name: "felt", play: felt, drive: 0.81, length: 0.162 },
    Sound { name: "long-sub", play: long_sub, drive: 0.68, length: 0.345 },
    Sound { name: "boom", play: boom, drive: 0.5, length: 0.419 },
];

const BEATER: u64 = 101;
const DUST: u64 = 102;
const HISS: u64 = 103;

/// A slack membrane struck by a felt beater: three modes at a loose head's
/// ratios, all bent down the glide as the head relaxes, and the felt's soft
/// thud through a low-pass, so the attack is a push rather than a click.
fn felt(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 38.0, fast: 150.0, fast_tau: 0.008, slow: 100.0, slow_tau: 0.04 };
    const MODES: [(f64, f64, f64); 3] = [(1.0, 0.13, 1.0), (1.52, 0.04, 0.12), (2.1, 0.03, 0.1)];
    const FELT: f64 = 0.004;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(FELT, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_500.0, 0.707, fs);
        v.studio.band[1].set(900.0, 0.707, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, MODES.len());
    }
    let beater = pulse(t, FELT);
    let (head, _) = v.bank.tick(beater);
    let st = &mut v.studio;
    let thud = st.band[0].lp(st.noise(BEATER) * (-t / 0.003).exp());
    let x = head * 1.6 + thud * 4.0;
    st.band[1].lp(warm(x, 1.4)) * trim(t, 0.13, 0.04)
}

/// A triangle on a long glide into the sub, its octave over the first
/// 60 ms, rounded to a near-sine by a low-pass that keeps its third harmonic
/// and leaning into the tape, with a deeper wow than the others — a kick off
/// a worn cassette — and the dust of the record it came from crackling in
/// its tail.
fn long_sub(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 36.0, fast: 160.0, fast_tau: 0.008, slow: 60.0, slow_tau: 0.06 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(240.0, 0.707, fs);
        st.band[1].set(5_000.0, 0.8, fs);
        st.band[2].set(1_200.0, 0.707, fs);
    }
    let f = GLIDE.at(t) * wow(t, 0.012, 0.9, 0.6);
    let p = st.ramp(0, f, fs);
    let tri = 4.0 * (p - 0.5).abs() - 1.0;
    // A quick first drop and a long, low tail: the sub hangs on after the
    // hit has gone.
    let tail = 0.75 * fall(t, 0.1) + 0.25 * fall(t, 0.5);
    let amp = rise(t, 0.002) * (0.3 + 0.7 * (-t / 0.02).exp()) * tail;
    let second = st.sine(1, 2.0 * f, fs) * amp * 0.8 * (-t / 0.06).exp();
    let body = lean(st.band[0].lp(tri * amp + second) * 1.6, 2.0, 0.5);
    let tick = st.band[2].hp(st.noise(BEATER)) * (-t / 0.0012).exp();
    let dust = st.band[1].bp(st.grain(DUST, 120.0, 1.0, fs)) * fall(t, 0.3);
    warm(body, 1.2) + tick * 0.04 + dust * 0.3
}

/// A loose, boomy drum more than a kick: two coupled modes near 100 and
/// 145 Hz ringing a quarter second from a soft mallet, a little bend as the
/// head settles, the mallet's knock on top, the floor's 50 Hz under it, and
/// the tape's hiss lifting with it and fading after.
fn boom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 97.0, fast: 70.0, fast_tau: 0.012, slow: 12.0, slow_tau: 0.08 };
    const MODES: [(f64, f64, f64); 3] = [(1.0, 0.2, 1.0), (1.48, 0.18, 1.1), (2.3, 0.05, 0.3)];
    const MALLET: f64 = 0.005;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(MALLET, fs), gain, 0.0, fs);
        }
        v.bank.couple(1, 0.2);
        v.studio.band[0].set(900.0, 0.707, fs);
        v.studio.band[1].set(6_000.0, 0.5, fs);
        v.studio.band[2].set(1_800.0, 0.8, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, 2);
    }
    let (head, _) = v.bank.tick(pulse(t, MALLET));
    let st = &mut v.studio;
    let knock = st.band[2].bp(st.noise(BEATER)) * (-t / 0.004).exp();
    let hiss = st.band[1].bp(st.noise(HISS)) * rise(t, 0.01) * fall(t, 0.4);
    let sub = st.sine(0, 50.0, fs) * rise(t, 0.01) * fall(t, 0.3);
    st.band[0].lp(warm(head * 1.5, 1.3)) + knock * 0.12 + sub * 0.6 + hiss * 0.004
}
