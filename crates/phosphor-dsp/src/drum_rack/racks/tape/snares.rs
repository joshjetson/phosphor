//! Late Night Tape's snares and its clap: dark, warm and soft, the tops
//! rolled away by the tape — a muffled one at the bottom of the run, a snare
//! in a dark room at the top, and a clap whose hands take their time.

use super::super::super::*;
use super::super::lofi::wow;
use super::stage::{after, bursts, pulse, unit_area, warm, Sound};
use super::super::room::Space;
use super::super::shapes::{fall, rise};

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 5] = [
    Sound { name: "muffled", play: muffled, drive: 0.37, length: 0.161 },
    Sound { name: "dusty-crack", play: dusty_crack, drive: 0.74, length: 0.179 },
    Sound { name: "warm-body", play: warm_body, drive: 0.4, length: 0.196 },
    Sound { name: "buzz", play: buzz, drive: 0.46, length: 0.283 },
    Sound { name: "dark-room", play: dark_room, drive: 1.05, length: 0.297 },
];

#[rustfmt::skip]
pub(super) const CLAPS: [Sound; 1] = [
    Sound { name: "slow-hands", play: slow_hands, drive: 0.98, length: 0.269 },
];

const WIRES: u64 = 111;
const STICK: u64 = 112;
const RATTLE: u64 = 113;
const HANDS: u64 = 114;
const THUMP: u64 = 115;

/// A dark, close room for the last snare: walls near, a tail that keeps the
/// drum's low mids and loses its top.
const DARK_ROOM: Space = Space {
    taps: [(5.0, 0.55), (9.0, 0.45), (14.0, 0.35), (21.0, 0.25), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.7,
    damp: 3_500.0,
    size: 0.9,
    early: 0.5,
    tail: 0.6,
};

/// A small plate for the clap, dark at the top.
const CLAP_PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.008,
    rt60: 0.5,
    damp: 6_000.0,
    size: 1.15,
    early: 0.0,
    tail: 0.5,
};

/// A snare with a towel on it, sampled off a record with the bass under it:
/// A snare with a towel on it, sampled off a record with the bass under it:
/// four short head modes from a stick, a breath of wires under 3.5 kHz, the
/// stick's tap, and the low thump of whatever was playing with it, all under
/// 2.6 kHz but the thump.
fn muffled(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 4] =
        [(205.0, 0.09, 0.3), (301.0, 0.08, 0.5), (480.0, 0.06, 0.35), (860.0, 0.05, 0.45)];
    const TIP: f64 = 0.0008;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(3_500.0, 0.707, fs);
        v.studio.band[1].set(1_000.0, 0.8, fs);
        v.studio.band[2].set(2_600.0, 0.707, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    let wires = st.band[0].lp(st.noise(WIRES)) * rise(t, 0.0005) * fall(t, 0.2);
    let tap = st.band[1].bp(st.noise(STICK)) * (-t / 0.0012).exp();
    let thump = st.sine(0, 55.0, fs) * rise(t, 0.004) * fall(t, 0.18) + st.sine(1, 88.0, fs) * fall(t, 0.12) * 1.5;
    let x = head * 1.2 + wires * 1.6 + tap * 7.0;
    st.band[2].lp(x) + thump * 0.3
}

/// The crack of a snare in the low mids — noise in a wide band at 1.7 kHz
/// and a darker one at 700 Hz — over a faint body that drops a little as it
/// is struck, all through the tape's roll-off twice, so nothing above 4 kHz
/// is left of the crack.
fn dusty_crack(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_700.0, 0.6, fs);
        st.band[1].set(3_600.0, 0.707, fs);
        st.band[2].set(3_600.0, 0.707, fs);
        st.band[3].set(700.0, 0.9, fs);
    }
    let n = st.noise(WIRES) * rise(t, 0.0005) * (0.35 * fall(t, 0.2) + 0.65 * fall(t, 0.05));
    let crack = st.band[0].bp(n) * 3.0 + st.band[3].bp(n) * 2.0;
    let body = st.sine(0, 242.0 * (1.0 + 0.12 * (-t / 0.008).exp()), fs) * fall(t, 0.07);
    let x = crack + body * 0.2;
    let once = st.band[1].lp(warm(x, 1.3));
    st.band[2].lp(once)
}

/// A body you hear as much as a crack: a 230 Hz head whose phase the wires'
/// noise shakes, so the buzz is in the drum rather than laid over it, a
/// band of low-mid wires, and the bright wires arriving 20 ms late — all
/// through a compressor slow enough to let the stick in softly and bring the
/// ring up.
fn warm_body(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(900.0, 0.707, fs);
        st.band[1].set(3_000.0, 0.8, fs);
        st.band[2].set(6_000.0, 0.707, fs);
        st.band[3].set(500.0, 1.0, fs);
    }
    let shake = st.band[0].lp(st.noise(RATTLE));
    let p = st.ramp(0, 230.0, fs);
    let head = (std::f64::consts::TAU * p + 2.5 * shake).sin() * fall(t, 0.12);
    let low = st.band[3].bp(st.noise(STICK)) * rise(t, 0.003) * fall(t, 0.16);
    let wires = st.band[1].bp(st.noise(WIRES)) * rise(t, 0.02) * fall(t, 0.22);
    let thump = st.sine(1, 62.0, fs) * fall(t, 0.14);
    let x = head * 1.0 + low * 3.5 + wires * 1.3 + thump * 0.3;
    let held = st.compress(x, 0.008, 0.06, 2.0, 2.0, fs);
    st.band[2].lp(held)
}

/// Loose wires buzzing against a slack head: noise gated by a 47 Hz rattle
/// — the wires slapping the head over and over — under 2.4 kHz, and two
/// head modes ringing with it, everything soft at the front.
fn buzz(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 2] = [(178.0, 0.12, 0.6), (285.0, 0.12, 0.6)];
    const STROKE: f64 = 0.003;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(STROKE, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_400.0, 0.707, fs);
        v.studio.band[1].set(500.0, 0.8, fs);
        v.studio.band[2].set(140.0, 0.707, fs);
        v.studio.band[3].set(1_400.0, 0.707, fs);
    }
    let (head, _) = v.bank.tick(pulse(t, STROKE));
    let st = &mut v.studio;
    let slap = 0.5 + 0.5 * st.sine(0, 47.0 * wow(t, 0.04, 3.0, 0.0), fs);
    let rattle = st.noise(RATTLE) * slap * slap * slap * rise(t, 0.008) * fall(t, 0.28);
    let dark = st.band[0].lp(rattle);
    let low = st.band[1].bp(rattle);
    let wires = st.band[2].hp(dark) + st.band[3].lp(low) * 1.5;
    wires * 2.5 + head * 2.0
}

/// A snare in a dark, close room: a crack that swells in over 18 ms and a
/// 228 Hz body, then the room — its walls a few milliseconds off and a tail
/// with no top to it, which carries the drum's low mids on after it — and
/// the floor's low boom, 48 and 90 Hz, under the lot.
fn dark_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_000.0, 0.6, fs);
        st.band[1].set(9_000.0, 0.707, fs);
        st.band[2].set(500.0, 0.9, fs);
        v.era.room.tune(&DARK_ROOM, fs);
    }
    let n = st.noise(WIRES) * rise(t, 0.018) * fall(t, 0.15);
    let crack = st.band[0].bp(n) * 2.4 + st.band[2].bp(n) * 1.5;
    let body = st.sine(0, 228.0 * (1.0 + 0.08 * (-t / 0.01).exp()), fs) * fall(t, 0.08);
    let dry = st.band[1].lp(crack + body * 0.3);
    let boom = st.sine(1, 48.0, fs) * rise(t, 0.01) * fall(t, 0.35) + st.sine(2, 90.0, fs) * fall(t, 0.2) * 2.4;
    let room = v.era.room.tick(dry);
    dry + room * 0.75 + boom * 0.07
}

/// Hands that take their time: five claps spread over 80 ms, each a little
/// harder than the last, each its own colour in the low mids, into a small
/// dark plate — a few people clapping on the beat in a room, not a
/// machine's four bursts.
fn slow_hands(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [(f64, f64, f64); 5] =
        [(0.0, 900.0, 0.25), (0.021, 1_300.0, 0.4), (0.04, 1_100.0, 0.55), (0.06, 1_600.0, 1.0), (0.074, 1_200.0, 0.8)];
    let st = &mut v.studio;
    if st.n == 0 {
        for (k, &(_, hz, _)) in AT.iter().enumerate() {
            st.band[k].set(hz, 1.0, fs);
        }
        st.band[5].set(10_000.0, 0.707, fs);
        st.band[6].set(200.0, 0.707, fs);
        st.band[7].set(700.0, 0.8, fs);
        v.era.room.tune(&CLAP_PLATE, fs);
    }
    let mut x = 0.0;
    for (k, &(at, _, gain)) in AT.iter().enumerate() {
        x += st.band[k].bp(st.noise(HANDS + k as u64)) * bursts(t, &[at], 0.004) * gain;
    }
    let tail = st.band[7].bp(st.noise(THUMP)) * after(t, 0.074, 0.18) * 0.35;
    let dark = st.band[5].lp(x + tail);
    let dry = st.band[6].hp(dark);
    let plate = v.era.room.tick(dry);
    warm(dry * 2.0 + plate * 1.0, 1.2)
}
