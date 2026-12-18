//! Paper Room's kicks: soft drums for under found sounds — a boxy thud at
//! the bottom of the run, a round kick off an old sampler at the top.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{trim, warm, Glide, Sound};

#[rustfmt::skip]
pub(super) const KICKS: [Sound; 3] = [
    Sound { name: "box-thud", play: box_thud, drive: 0.3, length: 0.141 },
    Sound { name: "beating", play: beating, drive: 0.71, length: 0.143 },
    Sound { name: "old-sampler", play: old_sampler, drive: 0.78, length: 0.232 },
];

const HISS: u64 = 241;
const TAP: u64 = 242;

/// A thud more than a kick, as if a box were struck: a square wave held at
/// 128 Hz through a low-pass at 300 Hz, so its odd harmonics round into a
/// hollow tone, the box's own 100 Hz under it and the knuckle's tap on it,
/// cut where the sample ends.
fn box_thud(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(300.0, 0.707, fs);
        st.band[1].set(300.0, 0.707, fs);
        st.band[2].set(1_000.0, 0.707, fs);
    }
    let square = if st.ramp(0, 128.0 * (1.0 + 0.05 * (-t / 0.01).exp()), fs) < 0.5 { 1.0 } else { -1.0 };
    let amp = rise(t, 0.001) * (0.7 + 0.3 * (-t / 0.02).exp()) * if t < 0.1 { 1.0 } else { fall(t - 0.1, 0.05) };
    let once = st.band[0].lp(square * amp);
    let under = st.sine(1, 100.0, fs) * amp;
    let knock = st.band[2].hp(st.noise(TAP)) * (-t / 0.002).exp();
    (st.band[1].lp(once) * 1.6 + under + knock * 0.3) * trim(t, 0.13, 0.02)
}

/// Two sines a few hertz apart near 77 Hz, so the kick swells and thins as
/// they beat against each other, after a quick drop from the strike, over a
/// third sine a fourth below — and the faint hiss of the tape it was
/// bounced to, lifting with it.
fn beating(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 76.0, fast: 140.0, fast_tau: 0.006, slow: 10.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.7, fs);
    }
    let f = GLIDE.at(t);
    let amp = rise(t, 0.001) * if t < 0.045 { 1.0 } else { fall(t - 0.045, 0.1) };
    let pair = (st.sine(0, f, fs) + st.sine(1, f * 1.055, fs)) * 0.5 * amp + st.sine(2, f * 0.72, fs) * 0.45 * amp;
    let hiss = st.band[0].bp(st.noise(HISS)) * rise(t, 0.015) * fall(t, 0.08);
    warm(pair, 1.3) + hiss * 0.012
}
/// A round kick played back from an old sampler: a sine on a long glide
/// into the 40s, read out at 26 kHz and twelve bits — the held words and the
/// coarse steps are the grain on it — with the surface hiss of the record
/// it was sampled from on the first 70 ms.
fn old_sampler(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 46.0, fast: 150.0, fast_tau: 0.006, slow: 70.0, slow_tau: 0.07 };
    const RATE: f64 = 26_040.0;
    const STEPS: f64 = 2_048.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.5, fs);
        // s[0]: the converter's clock; s[1]: the word it holds.
        st.s[0] = 1.0;
    }
    let amp = rise(t, 0.001) * (0.4 + 0.6 * (-t / 0.015).exp()) * if t < 0.15 { 1.0 } else { fall(t - 0.15, 0.1) };
    let y = st.sine(0, GLIDE.at(t), fs) * amp;
    st.s[0] += RATE / fs;
    if st.s[0] >= 1.0 {
        st.s[0] -= 1.0;
        st.s[1] = (y * STEPS).round() / STEPS;
    }
    let hiss = st.band[0].hp(st.noise(HISS)) * (-t / 0.035).exp();
    st.s[1] + hiss * 0.08
}
