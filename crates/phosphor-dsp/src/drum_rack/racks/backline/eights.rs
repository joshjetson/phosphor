//! The 808s, from A0 up, the bottom ten keys: a short punchy one at the
//! bottom and the longest held ones at the top.
//!
//! An 808 here is a bass note before it is a drum: a sub sine on a glide,
//! held for as long as a producer let the sample run. What separates one
//! from another is how the body is made — a pinged resonator, a waveshaped
//! sine, two detuned saws, a rectified wave, an FM knock, a lone mode, a
//! filtered triangle, an octave layer, a clipped sine, a bent slide — and
//! every glide is a measured one, fitted to two exponentials from a
//! character's pitch track. They are tuned as their references were: seven
//! to C1, two to G1 and one to C2. TUNE on the BD strip retunes all ten to
//! a song's key.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{lean, pulse, trim, unit_area, warm, Glide};
use super::Sound;

/// The kit's kick: the 808 nearest the middle of all the references, and
/// the nearest of the ten to most of them. Its second is the classic glide.
pub(super) const TYPICAL: &str = "sine";
pub(super) const SECOND: &str = "glide";

// Each is driven only as far as the panel's drive stage holds its level: an
// 808's body is a sustained wave, and pushed into the limiter as a drum's
// transient is, the DRIVE knob would take its loudness away instead of
// warming it. All ten peak alike; their weight differs in the body.
#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 10] = [
    Sound { name: "short", play: short, drive: 0.415, length: 0.33 },
    Sound { name: "clean", play: clean, drive: 1.173, length: 1.6 },
    Sound { name: "reese", play: reese, drive: 0.672, length: 1.32 },
    Sound { name: "rectified", play: rectified, drive: 0.458, length: 1.5 },
    Sound { name: "knock", play: knock, drive: 0.701, length: 1.84 },
    Sound { name: "sine", play: sine, drive: 0.179, length: 1.93 },
    Sound { name: "glide", play: glide, drive: 0.5, length: 2.0 },
    Sound { name: "octave", play: octave, drive: 0.643, length: 2.42 },
    Sound { name: "saturated", play: saturated, drive: 0.672, length: 3.93 },
    Sound { name: "slide", play: slide, drive: 0.529, length: 3.95 },
];

/// The notes they are tuned to.
const C1: f64 = 32.70;
const G1: f64 = 49.0;
const C2: f64 = 65.41;

// Noise tags: no two layers of one sound read the same noise.
const TICK: u64 = 81;
const AIR: u64 = 82;

/// A sine on a steep glide from the low mids, leaned into a waveshaper for
/// its second harmonic, held 180 ms and let go, with a soft tick on top:
/// the short, punchy 808 that sits between a kick and a bass note.
fn short(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 280.0, fast_tau: 0.009, slow: 50.0, slow_tau: 0.08 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.9, fs);
    }
    let amp = rise(t, 0.0008)
        * (0.45 + 0.55 * (-t / 0.04).exp())
        * if t < 0.18 { 1.0 } else { fall(t - 0.18, 0.17) };
    let body = st.sine(0, GLIDE.at(t), fs) * amp;
    let tick = st.band[0].bp(st.noise(TICK) * (-t / 0.001).exp());
    lean(body, 3.0, 0.9) + tick * 0.15
}

/// The circuit itself: a resonator pinged by one short pulse, its corner
/// swept down the measured glide, ringing on its own Q — the drum's whole
/// life is the resonance letting go, clean, with nothing laid on it.
fn clean(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 105.0, fast_tau: 0.0123, slow: 31.0, slow_tau: 0.05 };
    const PING: f64 = 0.004;
    // A Q of 38 rings about a second and a half at C1.
    const Q: f64 = 38.0;
    let st = &mut v.studio;
    let x = pulse(t, PING) * unit_area(PING, fs);
    st.sweep[0].bandpass(x, GLIDE.at(t), Q, fs) * 40.0
}

/// Two saws a few cents apart, their beat swinging the pitch the ear hears,
/// low-passed twice at 110 Hz and held — the growling C2 808 of a reese bass,
/// cut where the sample ended.
fn reese(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C2, fast: 0.0, fast_tau: 0.01, slow: 20.0, slow_tau: 0.03 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(110.0, 0.8, fs);
        st.band[1].set(110.0, 0.6, fs);
    }
    let f = GLIDE.at(t);
    let a = 2.0 * st.ramp(0, f * 0.994, fs) - 1.0;
    let b = 2.0 * st.ramp(1, f * 1.006, fs) - 1.0;
    let once = st.band[0].lp(a + b);
    let saw = st.band[1].lp(once);
    // The filter opens for the first few tens of milliseconds: the buzz of
    // the saws is heard on the strike and then closes over.
    let edge = (a + b) * 0.25 * (-t / 0.03).exp();
    let amp = rise(t, 0.004) * fall(t, 5.0);
    warm((saw * 1.1 + edge) * amp, 1.4) * trim(t, 1.26, 0.06)
}

/// A G1 sine through a full-wave rectifier blended back with a little of
/// itself: every half cycle turned upward, so the octave above outsings the
/// note — a distorted 808 whose loudest partial is G2, held flat out and
/// cut.
fn rectified(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: G1, fast: 40.0, fast_tau: 0.006, slow: 0.0, slow_tau: 0.02 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(700.0, 0.707, fs);
    }
    let x = st.sine(0, GLIDE.at(t), fs) * rise(t, 0.01);
    // The rectified wave less its mean, so it swings about zero.
    let rectified = 0.25 * x + (x.abs() - 2.0 / std::f64::consts::PI);
    st.band[0].lp(rectified) * 2.4 * fall(t, 4.0) * trim(t, 1.45, 0.06)
}

/// Two-operator FM at 1:2 whose index falls from 2.2 to a held 1.6 over
/// 30 ms, so the strike is a knock of upper partials that sounds an octave
/// and more above the note for an instant, and the long C1 body keeps a
/// little buzz under a light tanh.
fn knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 60.0, fast_tau: 0.015, slow: 0.0, slow_tau: 0.02 };
    let st = &mut v.studio;
    let f = GLIDE.at(t);
    let index = 1.6 + 0.6 * (-t / 0.03).exp();
    let modulator = st.sine(1, 2.0 * f, fs) * index;
    let p = st.ramp(0, f, fs);
    let y = (std::f64::consts::TAU * p + modulator).sin();
    let amp = rise(t, 0.006) * fall(t, 5.5);
    warm(y * amp, 1.8) * trim(t, 1.78, 0.06)
}

/// One mode of the bank and nothing else: a single complex resonator at C1
/// set ringing by a slow, rounded push, so there is no click at all — the
/// cleanest sine an 808 can be, falling a little and then cut.
fn sine(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PUSH: f64 = 0.012;
    if v.studio.n == 0 {
        v.bank.set(0, C1, 25.0, unit_area(PUSH, fs), 1.0, 0.0, fs);
    }
    let (y, _) = v.bank.tick(pulse(t, PUSH));
    y * 4.4 * trim(t, 1.87, 0.05)
}

/// A triangle core pushed into a tanh until its peaks flatten toward a
/// trapezoid, then rounded by a one-pole low-pass that follows the pitch, on
/// the long classic glide from the low mids: the 808 most beats use, its odd
/// harmonics plain under the note.
fn glide(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 100.0, fast_tau: 0.012, slow: 60.0, slow_tau: 0.035 };
    let st = &mut v.studio;
    let f = GLIDE.at(t);
    let p = st.ramp(0, f, fs);
    let tri = (2.0 * (1.0 - 4.0 * (p - 0.5).abs())).tanh();
    // A one-pole at four times the pitch takes the corners off.
    let k = 1.0 - (-std::f64::consts::TAU * 4.0 * f / fs).exp();
    st.s[0] += (tri - st.s[0]) * k;
    let amp = rise(t, 0.002) * fall(t, 2.5);
    st.s[0] * 1.5 * amp * trim(t, 1.95, 0.05)
}

/// Two sines stacked an octave apart, the upper a little softer, the way a
/// producer layered a G1 sub under its own octave so it would speak on small
/// speakers, both on one glide, with a little noise on the strike.
fn octave(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: G1, fast: 0.0, fast_tau: 0.01, slow: 51.0, slow_tau: 0.024 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_200.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let sub = st.sine(0, f, fs);
    let up = st.sine(1, 2.0 * f, fs);
    let amp = rise(t, 0.001) * (0.75 + 0.25 * (-t / 0.05).exp()) * fall(t, 9.0);
    let air = st.band[0].bp(st.noise(AIR) * (-t / 0.004).exp());
    ((sub * 0.7 + up * 0.55) * amp + air * 0.2) * trim(t, 2.35, 0.08)
}

/// A sine driven hard into a tanh and the buzz it makes taken back down by
/// a low-pass at 800 Hz, so what is left is a fat, rounded square under the
/// note — the overdriven 808 left ringing for four seconds.
fn saturated(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 100.0, fast_tau: 0.005, slow: 15.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(800.0, 0.707, fs);
    }
    let x = st.sine(0, GLIDE.at(t), fs) * rise(t, 0.003);
    let clipped = (x * 10.0).tanh();
    st.band[0].lp(clipped) * fall(t, 7.0) * trim(t, 3.85, 0.08)
}

/// A slide: the pitch starts most of an octave up and glides down with a
/// warble that dies away, through a curve that adds exactly a second and a
/// third harmonic (2x² − 1 and 4x³ − 3x) to the sine — the bent, gritty
/// 808 held the longest.
fn slide(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: C1, fast: 0.0, fast_tau: 0.05, slow: 62.0, slow_tau: 0.12 };
    let st = &mut v.studio;
    let warble = 1.0 + 0.18 * (-t / 0.15).exp() * st.sine(1, 9.0, fs);
    let x = st.sine(0, GLIDE.at(t) * warble, fs);
    let bent = x + 0.45 * (2.0 * x * x - 1.0) + 0.3 * (4.0 * x * x * x - 3.0 * x);
    bent * 0.75 * rise(t, 0.003) * fall(t, 30.0) * trim(t, 3.5, 0.6)
}
