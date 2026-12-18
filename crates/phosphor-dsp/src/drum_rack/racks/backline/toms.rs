//! The toms, the four keys after the 808s: the tightest at the bottom and
//! the longest ring at the top.
//!
//! The era's tom one-shots were few and far apart — a tight stick tom, an
//! analog one, a high ringing one and a long round body — so each of the
//! four is its own kind of drum rather than one head at four tunings: a
//! struck membrane, two oscillators, two pinged resonances and a plucked
//! loop. All four were cut short in the sampler, as their references were.

use super::super::super::*;
use super::super::acoustic::{BESSEL_ZERO, RETUNE_INTERVAL};
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim, unit_area, warm, Glide};
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 4] = [
    Sound { name: "stick-tom", play: stick_tom, drive: 2.0, length: 0.24 },
    Sound { name: "analog-tom", play: analog_tom, drive: 1.0, length: 0.3 },
    Sound { name: "ringing-tom", play: ringing_tom, drive: 1.6, length: 0.5 },
    Sound { name: "round-tom", play: round_tom, drive: 3.5, length: 0.56 },
];

/// The three toms a sequencer's tom rows play, low to high.
pub(super) const LOW: &str = "analog-tom";
pub(super) const MID: &str = "round-tom";
pub(super) const HIGH: &str = "ringing-tom";

// Noise tags: no two layers of one sound read the same noise.
const STICK: u64 = 91;
const SKIN: u64 = 92;

/// A struck membrane: five modes of a tensioned head at Bessel ratios over
/// 122 Hz, bent down by the strike as the head relaxes, under a stick's
/// bright, hard crack — a close-miked rack tom with all its attack left in.
fn stick_tom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 122.0, fast: 40.0, fast_tau: 0.01, slow: 0.0, slow_tau: 0.02 };
    const GAINS: [f64; 5] = [1.0, 0.5, 0.35, 0.25, 0.15];
    const BEAT: f64 = 0.008;
    if v.studio.n == 0 {
        for (k, &gain) in GAINS.iter().enumerate() {
            let hz = GLIDE.end * BESSEL_ZERO[k] / BESSEL_ZERO[0];
            v.bank.set(k, hz, 0.15 / (1.0 + k as f64 * 0.6), unit_area(BEAT, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_000.0, 0.7, fs);
        // The shell's air, under the head.
        v.studio.band[1].set(88.0, 3.0, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, GAINS.len());
    }
    let strike = pulse(t, BEAT);
    let (head, _) = v.bank.tick(strike);
    let st = &mut v.studio;
    let crack = st.band[0].bp(st.noise(STICK) * (-t / 0.0006).exp());
    let air = st.band[1].bp(strike) * 35.0 * fall(t, 0.12);
    (head * 1.6 + air + crack * 6.0) * trim(t, 0.2, 0.05)
}

/// Two oscillators, the way a drum machine's tom is made: a sine sweeping
/// down from a fifth above to 105 Hz and a second sine a fifth over it
/// that dies a little sooner, through a little tape warmth, with a puff of
/// noise for the skin.
fn analog_tom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 105.0, fast: 55.0, fast_tau: 0.02, slow: 0.0, slow_tau: 0.02 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let body = st.sine(0, f, fs) * rise(t, 0.001) * fall(t, 0.26);
    let fifth = st.sine(1, f * 1.5, fs) * fall(t, 0.2);
    let skin = st.band[0].lp(st.noise(SKIN)) * fall(t, 0.03);
    warm(body + fifth * 0.9 + skin * 1.2, 1.3) * trim(t, 0.25, 0.05)
}

/// A high tom heard as its two strongest resonances, each a fixed two-pole
/// pinged by one short strike: 255 Hz speaking first and dying fast, 306 Hz
/// ringing on half a second — the bright, singing tom of a small kit — with
/// the stick's tick on top.
fn ringing_tom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PING: f64 = 0.001;
    let st = &mut v.studio;
    if st.n == 0 {
        // A two-pole's ring is its Q over pi times its frequency.
        st.band[0].set(255.0, 31.0, fs);
        st.band[1].set(306.0, 130.0, fs);
        st.band[2].set(2_200.0, 0.8, fs);
    }
    let x = pulse(t, PING) * unit_area(PING, fs);
    let first = st.band[0].bp(x);
    let second = st.band[1].bp(x);
    let tick = st.band[2].bp(st.noise(STICK) * (-t / 0.0008).exp());
    (first * 20.0 + second * 8.0 + tick * 0.6) * trim(t, 0.45, 0.06)
}

/// A plucked loop: a soft mallet's rounded push into a delay one period
/// of 125 Hz long, fed back through a low-pass that takes the upper partials
/// out within a few cycles, so what rings for half a second is a nearly
/// pure, round fundamental — a floor tom played with a felt beater, whose
/// touch on the head is the faint tick over it.
fn round_tom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    // The loop's own filter lags, so the delay is cut short to land on 125 Hz.
    const HZ: f64 = 129.0;
    // Loss per trip round the loop: 40 dB in about 0.55 s.
    const KEEP: f64 = 0.955;
    const MALLET: f64 = 0.006;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_800.0, 0.8, fs);
    }
    let mallet = pulse(t, MALLET) * unit_area(MALLET, fs) * 6.0;
    let felt = st.band[0].bp(st.noise(SKIN) * (-t / 0.001).exp());
    let back = st.line.read_frac(fs / HZ - 1.5, st.n);
    // A one-pole at 600 Hz in the loop: the damping.
    let k = 1.0 - (-std::f64::consts::TAU * 600.0 / fs).exp();
    st.s[0] += (back - st.s[0]) * k;
    let y = mallet + KEEP * st.s[0];
    st.line.write(y);
    (st.s[0] * 18.0 + felt * 0.3) * trim(t, 0.5, 0.06)
}
