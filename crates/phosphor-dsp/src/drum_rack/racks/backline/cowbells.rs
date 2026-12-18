//! The cowbells, two keys: a bright one struck with a stick at the bottom,
//! a dark, hollow one that holds before it lets go at the top.
//!
//! Neither is the drum machine's pair of square waves through a band-pass.
//! One is the bell's own metal — a handful of inharmonic modes of a struck
//! box — and the other is a tube of air and metal fed back on itself.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::trim;
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 2] = [
    Sound { name: "stick-bell", play: stick_bell, drive: 1.0, length: 0.235 },
    Sound { name: "hollow-bell", play: hollow_bell, drive: 1.0, length: 0.36 },
];

const STICK: u64 = 71;
const MALLET: u64 = 72;

/// A struck box of thin metal: ten inharmonic modes, each split in two by
/// the box's seams so they beat, a 1.8 kHz mode the loudest at the strike,
/// the lowest at 656 Hz ringing on under it and the top ones gone in a few
/// tens of milliseconds, struck by a wooden stick whose tip is a burst of
/// hiss above 5 kHz, the thin metal's rattle under the ring.
fn stick_bell(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    // (Hz, −20 dB ring, gain)
    const MODES: [(f64, f64, f64); 10] = [
        (656.0, 0.25, 0.45),
        (1_833.0, 0.13, 1.0),
        (2_412.0, 0.06, 0.9),
        (3_154.0, 0.05, 0.9),
        (3_870.0, 0.045, 0.8),
        (4_466.0, 0.04, 0.8),
        (5_830.0, 0.05, 1.0),
        (6_480.0, 0.045, 0.9),
        (7_310.0, 0.04, 0.8),
        (8_620.0, 0.035, 0.7),
    ];
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(2 * k, hz, ring, 1.0, gain, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.013, ring * 0.8, 1.0, gain * 0.7, 0.0, fs);
            v.bank.strike(2 * k, 1.0);
            v.bank.strike(2 * k + 1, 1.0);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
        v.studio.band[1].set(2_600.0, 0.8, fs);
    }
    let (metal, _) = v.bank.tick(0.0);
    let st = &mut v.studio;
    let tip = st.band[0].hp(st.noise(STICK)) * (-t / 0.0015).exp();
    // The thin metal's rattle against the stick and the hand holding it.
    let rattle = st.band[1].bp(st.noise(MALLET)) * fall(t, 0.12);
    (metal * 0.25 + tip * 0.7 + rattle * 0.15) * trim(t, 0.19, 0.09)
}

/// A hollow bell as a tuned feedback loop: a short burst of soft mallet noise
/// into a 665 Hz delay fed back through a low-pass and a gentle saturator, so
/// the fundamental rings with only a little of its overtones — then the
/// player's hand closes on the bell after a quarter of a second. The stick
/// that struck it is heard on top.
fn hollow_bell(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PITCH: f64 = 665.0;
    const FEEDBACK: f64 = 0.996;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 0.707, fs);
        st.band[1].set(2_500.0, 0.707, fs);
        st.band[2].set(PITCH, 2.0, fs);
        st.band[3].set(1_500.0, 0.707, fs);
    }
    let mallet = st.band[1].lp(st.noise(MALLET)) * rise(t, 0.0005) * fall(t, 0.03);
    let stick = st.band[3].hp(st.noise(STICK)) * (-t / 0.003).exp();
    let back = st.s[0];
    let tube = st.delay(mallet + FEEDBACK * back, fs / PITCH - 1.0);
    st.s[0] = (st.band[0].lp(tube) * 1.2).tanh() / 1.2;
    let body = st.band[2].bp(tube);
    (tube * 1.2 + body * 2.0 + stick * 1.5) * trim(t, 0.25, 0.13)
}
