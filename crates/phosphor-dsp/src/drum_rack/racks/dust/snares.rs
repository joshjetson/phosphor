//! Dust Knock's snares: snares with a body and a crack — a tight,
//! dark one at the bottom of the run, a crack in a small room at the top.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, unit_area, warm, Sound};

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 5] = [
    Sound { name: "comb-body", play: comb_body, drive: 3.12, length: 0.103 },
    Sound { name: "rim-crack", play: rim_crack, drive: 0.49, length: 0.109 },
    Sound { name: "head-wires", play: head_wires, drive: 0.67, length: 0.157 },
    Sound { name: "sizzle-top", play: sizzle_top, drive: 0.35, length: 0.174 },
    Sound { name: "crack-room", play: crack_room, drive: 0.61, length: 0.219 },
];

const WIRES: u64 = 211;
const STICK: u64 = 212;
const SIZZLE: u64 = 213;

/// The small room the last snare was played in: walls close, a short tail.
const SMALL_ROOM: Space = Space {
    taps: [(3.0, 0.5), (6.5, 0.4), (10.0, 0.3), (15.0, 0.2), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.35,
    damp: 6_000.0,
    size: 0.7,
    early: 0.5,
    tail: 0.45,
};

/// A short burst of noise into a comb tuned to the head — 240 Hz and its
/// overtones ringing out of the noise as a struck shell does — with a crack
/// in the low mids over it, and little past 2.5 kHz.
fn comb_body(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(800.0, 0.8, fs);
        st.band[1].set(2_500.0, 0.707, fs);
        st.band[2].set(1_000.0, 0.707, fs);
        // s[0]: the comb's last output.
    }
    let burst = st.band[2].lp(st.noise(STICK)) * (-t / 0.006).exp();
    let shell = burst + 0.7 * st.s[0];
    st.s[0] = st.delay(shell, fs / 240.0);
    let crack = st.band[0].bp(st.noise(WIRES)) * rise(t, 0.006) * fall(t, 0.1);
    let x = shell * 0.8 + crack * 1.2;
    st.band[1].lp(x)
}

/// A rimshot-sharp crack: the stick's tap rings three short modes of the
/// rim and shell — 500 Hz, 870 Hz and 1.9 kHz — under wires in a band at
/// 2.6 kHz, all gone in a tenth of a second.
fn rim_crack(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 3] = [(504.0, 0.05, 1.0), (870.0, 0.04, 0.9), (1_930.0, 0.03, 0.6)];
    const TIP: f64 = 0.0004;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_600.0, 0.7, fs);
        v.studio.band[1].set(10_000.0, 0.707, fs);
    }
    let (rim, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    let wires = st.band[0].bp(st.noise(WIRES)) * rise(t, 0.002) * fall(t, 0.11);
    let body = st.sine(0, 298.0, fs) * fall(t, 0.06);
    let x = rim * 0.4 + wires * 3.5 + body * 0.15;
    st.band[1].lp(x)
}

/// The boom bap snare: a 225 Hz head that drops as it is struck, and wires
/// that the head itself drives — noise shaken by how far the head swings,
/// so they buzz with it and stop with it — over a breath of loose wires and
/// a little of the kick the record had under it.
fn head_wires(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_200.0, 0.5, fs);
        st.band[1].set(9_000.0, 0.707, fs);
        st.band[2].set(700.0, 0.8, fs);
    }
    let head = st.sine(0, 225.0 * (1.0 + 0.1 * (-t / 0.006).exp()), fs) * rise(t, 0.0005) * fall(t, 0.12);
    let n = st.noise(WIRES);
    let drive = n * (head.abs() + 0.35 * fall(t, 0.16));
    let shaken = st.band[0].bp(drive) * 3.0 + st.band[2].bp(drive) * 2.0;
    let thump = st.sine(1, 56.0, fs) * fall(t, 0.14);
    let x = head * 0.25 + shaken + thump * 0.1;
    st.band[1].lp(warm(x, 1.2))
}

/// A body with a bright top: two head modes at 172 and 225 Hz, and wires
/// that are mostly sizzle — noise tilted up and banded at 6.5 kHz, with a
/// metallic edge from ring-modulating it at 5 kHz — ringing past the body,
/// over a band of loose wires at 650 Hz.
fn sizzle_top(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 2] = [(172.0, 0.07, 1.0), (225.0, 0.07, 1.0)];
    const STROKE: f64 = 0.0015;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STROKE, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(6_500.0, 0.8, fs);
        v.studio.band[1].set(650.0, 0.9, fs);
        v.studio.band[2].set(7_500.0, 0.707, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, STROKE));
    let st = &mut v.studio;
    let top = st.tilted(SIZZLE);
    let edge = top * st.sine(0, 5_000.0, fs);
    let sizzle = st.band[0].bp(top + edge * 0.5) * rise(t, 0.006) * fall(t, 0.18);
    let mid = st.band[1].bp(st.noise(WIRES)) * fall(t, 0.1);
    let x = head * 0.5 + sizzle * 4.0 + mid * 7.0;
    st.band[2].lp(x)
}

/// A crack and little else — noise in three bands, 600 Hz, 1.8 and 3.2 kHz,
/// over a faint 264 Hz body — played in
/// a small room whose walls answer it within 15 ms, which is what makes it
/// big without a body.
fn crack_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_800.0, 1.2, fs);
        st.band[1].set(3_200.0, 1.0, fs);
        st.band[2].set(600.0, 0.9, fs);
        st.band[3].set(8_000.0, 0.707, fs);
        v.era.room.tune(&SMALL_ROOM, fs);
    }
    let n = st.noise(WIRES) * rise(t, 0.008) * (0.4 * fall(t, 0.05) + 0.6 * fall(t, 0.2));
    let crack = st.band[0].bp(n) * 2.5 + st.band[1].bp(n) * 1.0 + st.band[2].bp(n) * 0.8;
    let body = st.sine(0, 264.0, fs) * fall(t, 0.08);
    let dry = st.band[3].lp(crack + body * 0.25);
    let room = v.era.room.tick(dry);
    dry + room * 0.8
}
