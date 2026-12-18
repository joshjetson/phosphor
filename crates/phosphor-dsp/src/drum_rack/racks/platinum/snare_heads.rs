//! The snares that are a struck head: a batter's modes rung by a stick, and
//! the wires under it, each a different answer to what the head is and what
//! strikes it. Their places in the family's run are in `snares`.

use super::super::super::*;
use super::super::acoustic::{plate_ratio, BESSEL_ZERO, RETUNE_INTERVAL};
use super::super::shapes::{fall, rise};
use super::snares::{AIR, BUZZ, CRACK, WIRES};
use super::stage::{pulse, unit_area};

/// A batter head's four lowest modes struck hard over the bleed of the kick
/// it was recorded with, and the wires under a 9 kHz low-pass: mostly head.
pub(super) fn thud(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HEAD: [(f64, f64, f64); 4] = [(288.0, 0.045, 1.0), (458.0, 0.03, 0.7), (616.0, 0.025, 0.5), (763.0, 0.02, 0.35)];
    const STICK: f64 = 0.0008;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in HEAD.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STICK, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(9_000.0, 0.707, fs);
        v.studio.band[1].set(1_500.0, 0.7, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(1.0 + 0.06 * (-t / 0.005).exp(), HEAD.len());
    }
    let (head, _) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let bleed = st.sine(0, 55.0, fs) * fall(t, 0.09) * rise(t, 0.002);
    let pink = st.pink(WIRES);
    let high = st.band[1].hp(pink);
    let wires = st.band[0].lp(high) * fall(t, 0.07);
    head * 1.4 + bleed * 1.0 + wires * 8.0
}

/// The physics: two batter-head modes, struck, drive a set of wires that
/// bounce against the bottom head and land — the buzz is the landings, not
/// an envelope on noise — band-passed to the wires' 3 kHz.
pub(super) fn live_wires(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HEAD: [(f64, f64, f64); 2] = [(236.0, 0.09, 1.0), (378.0, 0.06, 0.6)];
    const STICK: f64 = 0.0006;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in HEAD.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STICK, fs), gain, 1.0, fs);
        }
        v.wires.arm(0.55);
        v.studio.band[0].set(3_000.0, 0.8, fs);
        v.studio.band[1].set(1_200.0, 0.707, fs);
        v.studio.band[2].set(7_000.0, 0.707, fs);
    }
    let (head, far) = v.bank.tick(pulse(t, STICK));
    // A light stroke: thrown hard, the strands stay in the air and the buzz
    // turns into a few loud slaps.
    let buzz = v.wires.tick(far * 0.1, 1.0 / fs);
    let st = &mut v.studio;
    let wires = st.band[0].bp(st.noise(WIRES) * buzz);
    let pink = st.pink(AIR);
    let air = st.band[1].hp(pink) * fall(t, 0.02);
    st.band[2].lp(head * 0.05 + wires * 0.6 + air * 0.6)
}

/// Two heads and the wires between them: six batter modes from 401 Hz,
/// each handing some of its ring up to the next but one — the coupling that
/// spreads a hard stroke's energy upward — and the wires as noise riding
/// the far head's own motion, so they buzz at the drum's pitch.
pub(super) fn coupled(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HEAD: [(f64, f64, f64); 6] =
        [(401.0, 0.045, 1.0), (642.0, 0.04, 0.8), (861.0, 0.035, 0.6), (1_093.0, 0.03, 0.5), (1_340.0, 0.03, 0.4), (1_590.0, 0.03, 0.3)];
    const STICK: f64 = 0.0005;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in HEAD.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STICK, fs), gain, gain, fs);
        }
        v.bank.couple(2, 0.5);
        v.studio.band[0].set(2_800.0, 0.8, fs);
        v.studio.band[1].set(8_000.0, 0.707, fs);
    }
    let (head, far) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let wires = st.band[0].bp(st.noise(WIRES) * far.abs());
    st.band[1].lp(head * 0.3 + wires * 5.0)
}

/// A rimshot: the stick across head and rim at once — the rim's five hard,
/// inharmonic, short modes from 439 Hz to 2.9 kHz struck by a very short
/// tap, and the stick's own crack — over a little wire, the top rolled off
/// at 6 kHz.
pub(super) fn rimshot(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const RIM: [(f64, f64, f64); 5] =
        [(439.0, 0.05, 0.4), (1_230.0, 0.025, 1.2), (1_870.0, 0.02, 1.2), (2_410.0, 0.015, 1.0), (2_930.0, 0.012, 0.8)];
    const TAP: f64 = 0.0002;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in RIM.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TAP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_200.0, 0.7, fs);
        v.studio.band[1].set(6_000.0, 0.707, fs);
        v.studio.band[2].set(3_000.0, 1.0, fs);
    }
    let (rim, _) = v.bank.tick(pulse(t, TAP));
    let st = &mut v.studio;
    let crack = st.band[2].bp(st.noise(CRACK) * (-t / 0.0005).exp());
    let pink = st.pink(WIRES);
    let wires = st.band[0].bp(pink) * rise(t, 0.0005) * fall(t, 0.2);
    st.band[1].lp(rim + crack * 1.5 + wires * 1.5)
}

/// A head left ringing with no tape on it: eight membrane modes at the
/// Bessel ratios from 560 Hz, the higher ones ringing longest — the overtone
/// a producer would usually have damped, kept — over short wires.
pub(super) fn ringing_head(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const STICK: f64 = 0.0006;
    if v.studio.n == 0 {
        for (k, &zero) in BESSEL_ZERO.iter().enumerate() {
            let hz = 560.0 * zero / BESSEL_ZERO[0];
            v.bank.set(k, hz, 0.05 + 0.01 * k as f64, unit_area(STICK, fs), 1.0 / (1.0 + 0.3 * k as f64), 0.0, fs);
        }
        v.studio.band[0].set(2_500.0, 0.9, fs);
        v.studio.band[1].set(9_000.0, 0.707, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let pink = st.pink(WIRES);
    let wires = st.band[0].bp(pink) * fall(t, 0.12);
    st.band[1].lp(head + wires * 4.0)
}

/// The wires as metal rather than noise: twenty-four short, close modes from
/// 1.3 to 6.4 kHz, each a strand rung by the stick as it is thrown off the
/// head and kept ringing by the buzz, over a two-mode body from 212 Hz that
/// drops as it settles.
pub(super) fn wire_modes(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const STRANDS: usize = 24;
    const STICK: f64 = 0.0003;
    if v.studio.n == 0 {
        for k in 0..STRANDS {
            v.bank.set(k, 1_300.0 * plate_ratio(k, 0.5, 1.0), 0.05, 1.0, 1.0, 0.0, fs);
        }
    }
    let buzz = v.studio.noise(BUZZ) * rise(t, 0.0005) * (0.3 + 0.7 * (-t / 0.01).exp()) * fall(t, 0.1);
    let (wires, _) = v.bank.tick(buzz + pulse(t, STICK) * 3.0);
    let st = &mut v.studio;
    let settle = 1.0 + 0.08 * (-t / 0.005).exp();
    let body = st.sine(0, 212.0 * settle, fs) * fall(t, 0.12) + 0.8 * st.sine(1, 337.0 * settle, fs) * fall(t, 0.08);
    wires * 0.04 + body
}

/// A soft stick: a 4 ms rounded stroke, too slow to reach the head's top
/// modes, into a low head at 204 Hz, and wires that answer late and rise
/// over 12 ms — a hit that starts dark and opens.
pub(super) fn soft_mallet(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HEAD: [(f64, f64, f64); 5] =
        [(204.0, 0.08, 1.0), (331.0, 0.06, 0.9), (447.0, 0.05, 0.8), (518.0, 0.04, 0.7), (612.0, 0.035, 0.6)];
    const STICK: f64 = 0.004;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in HEAD.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STICK, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(800.0, 0.707, fs);
        v.studio.band[1].set(7_000.0, 0.707, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let pink = st.pink(WIRES) * rise(t, 0.012) * fall(t, 0.18);
    let high = st.band[0].hp(pink);
    st.band[1].lp(head + high * 3.0)
}
