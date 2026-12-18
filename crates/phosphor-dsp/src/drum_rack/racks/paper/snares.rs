//! Paper Room's snares and its snap: crisp, light and airy — a short boxy
//! snare at the bottom of the run, an airy one at the top, and a finger
//! snap in place of a clap.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, unit_area, Sound};

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 4] = [
    Sound { name: "cardboard", play: cardboard, drive: 0.24, length: 0.113 },
    Sound { name: "flam", play: flam, drive: 0.73, length: 0.138 },
    Sound { name: "crisp", play: crisp, drive: 0.91, length: 0.137 },
    Sound { name: "breath", play: airy, drive: 0.15, length: 0.15 },
];

#[rustfmt::skip]
pub(super) const SNAPS: [Sound; 1] = [
    Sound { name: "finger-snap", play: finger_snap, drive: 0.27, length: 0.022 },
];

const WIRES: u64 = 251;
const AIR: u64 = 252;
const SNAP: u64 = 253;

/// A snare like a struck box: noise through three resonances at 660 Hz,
/// 1.5 kHz and 2.5 kHz — a carton's panels — over a short 225 Hz body,
/// all of it gone in a tenth of a second.
fn cardboard(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PANELS: [(f64, f64); 3] = [(660.0, 1.4), (1_500.0, 1.0), (2_500.0, 0.9)];
    let st = &mut v.studio;
    if st.n == 0 {
        for (k, &(hz, _)) in PANELS.iter().enumerate() {
            st.band[k].set(hz, 4.0, fs);
        }
        st.band[3].set(8_000.0, 0.707, fs);
    }
    let n = st.noise(WIRES) * rise(t, 0.008) * fall(t, 0.1);
    let mut panels = 0.0;
    for (k, &(_, gain)) in PANELS.iter().enumerate() {
        panels += st.band[k].bp(n) * gain;
    }
    let body = st.sine(0, 225.0, fs) * fall(t, 0.06);
    st.band[3].lp(panels * 3.0 + body * 0.8)
}

/// Two strokes 22 ms apart, the second the harder — a flam, so the snare
/// arrives late and leans back — each a 340 Hz body and a band of wires at
/// 1.4 kHz.
fn flam(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const SECOND: f64 = 0.022;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_400.0, 0.7, fs);
        st.band[1].set(500.0, 0.9, fs);
        st.band[2].set(7_000.0, 0.707, fs);
    }
    let second = if t >= SECOND { rise(t - SECOND, 0.003) * fall(t - SECOND, 0.11) } else { 0.0 };
    let strokes = 0.7 * fall(t, 0.06) + second;
    let n = st.noise(WIRES) * strokes;
    let wires = st.band[0].bp(n) * 2.5 + st.band[1].bp(n) * 1.5;
    let body = st.sine(0, 342.0, fs) * strokes * 0.3;
    st.band[2].lp(wires + body)
}

/// A crisp snare from FM by noise: a 300 Hz tone whose phase the noise
/// throws about, which smears it into a body that is half tone and half
/// rattle, with a band of wires at 5 kHz over it and the faint thump of the
/// record's kick under it.
fn crisp(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.707, fs);
        st.band[1].set(5_000.0, 0.7, fs);
        st.band[2].set(8_000.0, 0.707, fs);
    }
    let throw = st.band[0].lp(st.noise(WIRES ^ 1)) * 6.0;
    let p = st.ramp(0, 300.0, fs);
    let body = (std::f64::consts::TAU * p + throw).sin() * rise(t, 0.003) * fall(t, 0.09);
    let top = st.band[1].bp(st.noise(WIRES)) * rise(t, 0.008) * fall(t, 0.14);
    let thump = st.sine(1, 50.0, fs) * fall(t, 0.1);
    st.band[2].lp(body * 0.4 + top * 1.8) + thump * 0.08
}

/// A light snare with air all over it: wires in a band at 2.5 kHz, two
/// ringing modes of a thin head at 660 and 870 Hz, a 225 Hz body, and noise
/// tilted up — most of it above 9 kHz — the wires and air held for 65 ms
/// and then let go.
fn airy(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 2] = [(660.0, 0.06, 1.0), (870.0, 0.05, 0.7)];
    const TIP: f64 = 0.0006;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(9_000.0, 0.707, fs);
        v.studio.band[1].set(2_500.0, 0.8, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    // Held for 65 ms, then let go quickly: a brushed, papery snare.
    let held = rise(t, 0.004) * if t < 0.065 { 1.0 } else { fall(t - 0.065, 0.09) };
    let air = st.band[0].hp(st.tilted(AIR)) * rise(t, 0.015) * held;
    let wires = st.band[1].bp(st.noise(WIRES)) * held;
    let body = st.sine(0, 225.0, fs) * fall(t, 0.05);
    head * 0.8 + air * 0.5 + wires * 8.0 + body * 0.15
}

/// A finger snap: the click of the finger meeting the palm, half a
/// millisecond of it, ringing bands at 3 and 6.5 kHz for a few
/// milliseconds, over the soft thud of the finger's pad and the room's air
/// after it.
fn finger_snap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 4.0, fs);
        st.band[1].set(6_500.0, 2.0, fs);
        st.band[2].set(600.0, 1.0, fs);
        st.band[3].set(5_000.0, 0.707, fs);
    }
    let click = st.noise(SNAP) * (-t / 0.0005).exp();
    let ring = st.band[0].bp(click) * 2.0 + st.band[1].bp(click) * 3.0;
    let pad = st.band[2].bp(st.noise(SNAP ^ 1)) * (-t / 0.006).exp();
    let tail = st.band[3].lp(st.noise(SNAP ^ 2)) * fall(t, 0.08) * 0.15;
    ring + click * 0.05 + pad * 0.12 + tail
}
