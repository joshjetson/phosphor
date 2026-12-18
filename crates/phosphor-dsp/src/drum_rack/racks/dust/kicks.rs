//! Dust Knock's kicks, from C2: short kicks that knock rather than boom —
//! cut off by the sampler at the bottom of the run, a fuller boom bap kick
//! with the record's surface on it at the top.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{lean, pulse, trim, Glide, Sound};

#[rustfmt::skip]
pub(super) const KICKS: [Sound; 4] = [
    Sound { name: "clipped-knock", play: clipped_knock, drive: 0.43, length: 0.049 },
    Sound { name: "knock", play: knock, drive: 0.54, length: 0.087 },
    Sound { name: "dusty-sub", play: dusty_sub, drive: 1.07, length: 0.138 },
    Sound { name: "boom-bap", play: boom_bap, drive: 0.87, length: 0.231 },
];

const SURFACE: u64 = 201;
const BEATER: u64 = 202;

/// A resonant low-pass struck by a pulse and swept down the glide, so the
/// drum is the filter's own ring falling from 140 to 70 Hz, leaning into a
/// transformer's second harmonic, its octave over the first 30 ms — then cut
/// by the sampler at 50 ms, the way a knock was chopped off the record.
fn clipped_knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 66.0, fast: 110.0, fast_tau: 0.01, slow: 50.0, slow_tau: 0.04 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(350.0, 0.707, fs);
    }
    let hit = pulse(t, 0.004) * 20.0;
    let f = GLIDE.at(t);
    let (lp, _, _) = st.sweep[0].tick(hit, f, 9.0, fs);
    let octave = st.sine(0, 2.0 * f, fs) * (-t / 0.03).exp() * 0.35;
    st.band[0].lp(lean(lp * 0.08, 3.5, 0.9) + octave) * trim(t, 0.04, 0.01)
}

/// The knock itself: a sine on a fast, short glide into the low 80s,
/// wave-folded at the strike — a fold gives it a hollow, boxy front that a
/// clip would make buzzy — and chopped at 85 ms.
fn knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 82.0, fast: 180.0, fast_tau: 0.008, slow: 20.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(400.0, 0.707, fs);
    }
    let fold = 1.0 + 1.6 * (-t / 0.015).exp();
    let y = (st.sine(0, GLIDE.at(t), fs) * fold * rise(t, 0.001)).sin() / fold.sin();
    st.band[0].lp(y) * trim(t, 0.075, 0.012)
}

/// A deep, short sub made of its fundamental and its own octave decaying at
/// different rates — the octave gone in 20 ms, so the attack is round and
/// the body is pure — with the faint snap of the beater and the record's
/// dust left on it after.
fn dusty_sub(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 52.0, fast: 60.0, fast_tau: 0.015, slow: 18.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.8, fs);
        st.band[1].set(7_000.0, 0.6, fs);
    }
    let f = GLIDE.at(t);
    let amp = rise(t, 0.002) * (0.06 + 0.94 * (-t / 0.0045).exp()) * if t < 0.09 { 1.0 } else { fall(t - 0.09, 0.09) };
    let body = st.sine(0, f, fs) * amp + st.sine(1, 2.0 * f, fs) * 0.35 * (-t / 0.02).exp();
    let snap = st.band[0].bp(st.noise(BEATER)) * (-t / 0.003).exp();
    let dust = st.band[1].bp(st.grain(SURFACE, 90.0, 1.0, fs)) * fall(t, 0.2);
    lean(body, 1.4, 0.2) + snap * 0.08 + dust * 0.1
}
/// A boom bap kick as it was made: a two-operator FM kick whose index falls
/// in 25 ms to a trace, so its front is bright and its body a sine with a
/// little edge left on it, on a long glide into the high 40s — and on top,
/// the surface of the record it was sampled from, hissing with it for 60 ms.
fn boom_bap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 48.0, fast: 90.0, fast_tau: 0.009, slow: 50.0, slow_tau: 0.1 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.5, fs);
        st.band[1].set(9_000.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let index = 0.3 + 1.9 * (-t / 0.025).exp();
    let modulator = st.sine(1, f, fs) * index;
    let p = st.ramp(0, f, fs);
    let amp = rise(t, 0.001) * (0.45 + 0.55 * (-t / 0.015).exp()) * if t < 0.15 { 1.0 } else { fall(t - 0.15, 0.1) };
    let body = (std::f64::consts::TAU * p + modulator).sin() * amp;
    let hiss = st.band[0].hp(st.noise(SURFACE)) * (-t / 0.03).exp();
    let surface = st.band[1].lp(hiss);
    body + surface * 0.3
}

