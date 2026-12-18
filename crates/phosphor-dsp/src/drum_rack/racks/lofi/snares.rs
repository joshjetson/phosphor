//! The snares, then the clap and the snap. The snares run from a tight,
//! dark comb of a shell at the bottom, through boxy, crisp and light ones,
//! the boom bap snare and the darker, warmer ones off tape, to a snare in a
//! dark room at the top; then a finger snap, and a clap whose hands take
//! their time.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{after, bursts, pulse, unit_area, warm, Sound};
use super::wow;

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 14] = [
    Sound { name: "comb-body", play: comb_body, drive: 3.15, length: 0.103 },
    Sound { name: "rim-crack", play: rim_crack, drive: 0.39, length: 0.109 },
    Sound { name: "cardboard", play: cardboard, drive: 0.24, length: 0.113 },
    Sound { name: "crisp", play: crisp, drive: 0.91, length: 0.137 },
    Sound { name: "flam", play: flam, drive: 0.73, length: 0.138 },
    Sound { name: "breath", play: breath, drive: 0.15, length: 0.15 },
    Sound { name: "head-wires", play: head_wires, drive: 0.67, length: 0.157 },
    Sound { name: "muffled", play: muffled, drive: 0.37, length: 0.161 },
    Sound { name: "sizzle-top", play: sizzle_top, drive: 0.35, length: 0.174 },
    Sound { name: "dusty-crack", play: dusty_crack, drive: 0.74, length: 0.179 },
    Sound { name: "warm-body", play: warm_body, drive: 0.4, length: 0.196 },
    Sound { name: "crack-room", play: crack_room, drive: 0.61, length: 0.219 },
    Sound { name: "buzz", play: buzz, drive: 0.46, length: 0.283 },
    Sound { name: "dark-room", play: dark_room, drive: 1.05, length: 0.297 },
];

#[rustfmt::skip]
pub(super) const CLAPS: [Sound; 2] = [
    Sound { name: "finger-snap", play: finger_snap, drive: 0.27, length: 0.022 },
    Sound { name: "slow-hands", play: slow_hands, drive: 0.98, length: 0.269 },
];

// Each layer's own noise, by tag. A tag's number is what its noise is, so
// these numbers stay as they are whatever the names.
const WIRES: u64 = 111;
const STICK: u64 = 112;
const RATTLE: u64 = 113;
const HANDS: u64 = 114;
const THUMP: u64 = 115;
const CRACK: u64 = 211;
const BURST: u64 = 212;
const SIZZLE: u64 = 213;
const LIGHT_WIRES: u64 = 251;
const AIR: u64 = 252;
const SNAP: u64 = 253;

/// The small room crack-room was played in: walls close, a short tail.
const SMALL_ROOM: Space = Space {
    taps: [(3.0, 0.5), (6.5, 0.4), (10.0, 0.3), (15.0, 0.2), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.35,
    damp: 6_000.0,
    size: 0.7,
    early: 0.5,
    tail: 0.45,
};

/// A dark, close room for dark-room, the last snare: walls near, a tail
/// that keeps the drum's low mids and loses its top.
const DARK_ROOM: Space = Space {
    taps: [(5.0, 0.55), (9.0, 0.45), (14.0, 0.35), (21.0, 0.25), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.7,
    damp: 3_500.0,
    size: 0.9,
    early: 0.5,
    tail: 0.6,
};

/// A small plate for slow-hands, dark at the top.
const CLAP_PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.008,
    rt60: 0.5,
    damp: 6_000.0,
    size: 1.15,
    early: 0.0,
    tail: 0.5,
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
    let burst = st.band[2].lp(st.noise(BURST)) * (-t / 0.006).exp();
    let shell = burst + 0.7 * st.s[0];
    st.s[0] = st.delay(shell, fs / 240.0);
    let crack = st.band[0].bp(st.noise(CRACK)) * rise(t, 0.006) * fall(t, 0.1);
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
    let wires = st.band[0].bp(st.noise(CRACK)) * rise(t, 0.002) * fall(t, 0.11);
    let body = st.sine(0, 298.0, fs) * fall(t, 0.06);
    let x = rim * 0.8 + wires * 3.5 + body * 0.15;
    st.band[1].lp(x)
}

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
    let n = st.noise(LIGHT_WIRES) * rise(t, 0.008) * fall(t, 0.1);
    let mut panels = 0.0;
    for (k, &(_, gain)) in PANELS.iter().enumerate() {
        panels += st.band[k].bp(n) * gain;
    }
    let body = st.sine(0, 225.0, fs) * fall(t, 0.06);
    st.band[3].lp(panels * 3.0 + body * 0.8)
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
    let throw = st.band[0].lp(st.noise(LIGHT_WIRES ^ 1)) * 6.0;
    let p = st.ramp(0, 300.0, fs);
    let body = (std::f64::consts::TAU * p + throw).sin() * rise(t, 0.003) * fall(t, 0.09);
    let top = st.band[1].bp(st.noise(LIGHT_WIRES)) * rise(t, 0.008) * fall(t, 0.14);
    let thump = st.sine(1, 50.0, fs) * fall(t, 0.1);
    st.band[2].lp(body * 0.4 + top * 1.8) + thump * 0.08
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
    let n = st.noise(LIGHT_WIRES) * strokes;
    let wires = st.band[0].bp(n) * 2.5 + st.band[1].bp(n) * 1.5;
    let body = st.sine(0, 342.0, fs) * strokes * 0.3;
    st.band[2].lp(wires + body)
}

/// A light snare with air all over it: wires in a band at 2.5 kHz, two
/// ringing modes of a thin head at 660 and 870 Hz, a 225 Hz body, and noise
/// tilted up — most of it above 9 kHz — the wires and air held for 65 ms
/// and then let go.
fn breath(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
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
    let wires = st.band[1].bp(st.noise(LIGHT_WIRES)) * held;
    let body = st.sine(0, 225.0, fs) * fall(t, 0.05);
    head * 0.8 + air * 0.5 + wires * 8.0 + body * 0.15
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
    let n = st.noise(CRACK);
    let drive = n * (head.abs() + 0.35 * fall(t, 0.16));
    let shaken = st.band[0].bp(drive) * 3.0 + st.band[2].bp(drive) * 2.0;
    let thump = st.sine(1, 56.0, fs) * fall(t, 0.14);
    let x = head * 0.25 + shaken + thump * 0.1;
    st.band[1].lp(warm(x, 1.2))
}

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
    let mid = st.band[1].bp(st.noise(CRACK)) * fall(t, 0.1);
    let x = head * 0.5 + sizzle * 4.0 + mid * 7.0;
    st.band[2].lp(x)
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
    let n = st.noise(CRACK) * rise(t, 0.008) * (0.4 * fall(t, 0.05) + 0.6 * fall(t, 0.2));
    let crack = st.band[0].bp(n) * 2.5 + st.band[1].bp(n) * 1.0 + st.band[2].bp(n) * 0.8;
    let body = st.sine(0, 264.0, fs) * fall(t, 0.08);
    let dry = st.band[3].lp(crack + body * 0.25);
    let room = v.era.room.tick(dry);
    dry + room * 0.8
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
