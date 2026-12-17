//! The snares, C5 to B5: a tight dry crack at the bottom, a distant roomy
//! one at the top.
//!
//! A recorded snare is three things at once — the batter head's few low
//! modes, the wires buzzing against the bottom head, and the room — and the
//! characters differ in which of those the producer kept and how hard they
//! squeezed it. Each recipe below is a different answer to that, not one
//! snare at several tunings. Most of the wires are pink noise: a microphone
//! and a sampler both roll the top off, and white noise through a high-pass
//! is a synthesizer's snare, not a recording's.

use super::super::super::*;
use super::super::acoustic::RETUNE_INTERVAL;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{bursts, pulse, trim, unit_area, warm};
use super::Sound;

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 12] = [
    Sound { name: "tight-crack", play: tight_crack, drive: 0.42, length: 0.058 },
    Sound { name: "thud", play: thud, drive: 0.22, length: 0.087 },
    Sound { name: "fat-comb", play: fat_comb, drive: 2.15, length: 0.14 },
    Sound { name: "dark-ring", play: dark_ring, drive: 1.25, length: 0.1 },
    Sound { name: "snappy", play: snappy, drive: 0.47, length: 0.11 },
    Sound { name: "live-wires", play: live_wires, drive: 0.5, length: 0.064 },
    Sound { name: "stacked", play: stacked, drive: 0.9, length: 0.14 },
    Sound { name: "squeezed", play: squeezed, drive: 3.0, length: 0.19 },
    Sound { name: "sizzle", play: sizzle, drive: 0.7, length: 0.17 },
    Sound { name: "plate", play: plate, drive: 1.6, length: 0.22 },
    Sound { name: "deep-tom", play: deep_tom, drive: 0.9, length: 0.24 },
    Sound { name: "far-room", play: far_room, drive: 0.86, length: 0.26 },
];

const WIRES: u64 = 21;
const CRACK: u64 = 22;
const BODY: u64 = 23;
const HANDS: u64 = 24;
const AIR: u64 = 25;

/// A bright plate with a short pre-delay, the snare's classic send.
const PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.008,
    rt60: 0.45,
    damp: 9_000.0,
    size: 1.3,
    early: 0.0,
    tail: 0.6,
};

/// The far room: walls first, then a tail, and little dry drum.
const FAR_ROOM: Space = Space {
    taps: [(9.0, 0.7), (14.0, 0.6), (21.0, 0.5), (29.0, 0.42), (37.0, 0.35)],
    predelay: 0.012,
    rt60: 0.7,
    damp: 6_000.0,
    size: 1.2,
    early: 0.6,
    tail: 0.6,
};

/// Two body sines a little over a fifth apart dropping 8% as the head
/// settles, a stick crack, and wires as two short bands — all of it gone in
/// 65 ms.
fn tight_crack(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.9, fs);
        st.band[1].set(5_500.0, 1.2, fs);
        st.band[2].set(2_000.0, 1.2, fs);
        st.band[3].set(9_000.0, 0.707, fs);
    }
    let settle = 1.0 + 0.08 * (-t / 0.004).exp();
    let body = (st.sine(0, 265.0 * settle, fs) + 0.6 * st.sine(1, 424.0 * settle, fs)) * fall(t, 0.05);
    let n = st.pink(WIRES) * fall(t, 0.06);
    let wires = st.band[0].bp(n) + 0.5 * st.band[1].bp(n);
    let crack = st.band[2].bp(pulse(t, 0.0003) * 6.0 + st.noise(CRACK) * (-t / 0.0015).exp());
    st.band[3].lp(body * 0.35 + wires * 3.0 + crack * 0.8)
}

/// A batter head's four lowest modes struck hard over the bleed of the kick
/// it was recorded with, and the wires under a 9 kHz low-pass: mostly head.
fn thud(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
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

/// The shell as a comb: dark noise excites a feedback delay one period of
/// 198 Hz long, which rings at the drum's pitch and its harmonics the way a
/// deep wooden shell does, with wires over it.
fn fat_comb(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PITCH: f64 = 198.0;
    const FEEDBACK: f64 = 0.85;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.707, fs);
        st.band[1].set(1_200.0, 0.707, fs);
        st.band[2].set(800.0, 0.707, fs);
        st.band[3].set(8_000.0, 0.707, fs);
    }
    let excite = st.band[2].lp(st.noise(BODY)) * fall(t, 0.015);
    let back = st.s[0];
    let shell = st.delay(excite + FEEDBACK * back, fs / PITCH - 1.0);
    st.s[0] = st.band[1].lp(shell);
    let pink = st.pink(WIRES);
    let high = st.band[0].hp(pink);
    let wires = st.band[3].lp(high) * rise(t, 0.01) * fall(t, 0.1);
    st.s[0] * 2.0 + wires * 2.0
}

/// Ring modulation: a 593 Hz tone against a 180 Hz one, so the drum's tone
/// is the two sidebands, 413 and 773 Hz, under noise kept below 4.5 kHz — a
/// dark, boxy snare off a sampler's low-pass.
fn dark_ring(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_500.0, 0.707, fs);
        st.band[1].set(4_500.0, 0.707, fs);
        st.band[2].set(1_800.0, 1.0, fs);
    }
    let ring = st.sine(0, 593.0, fs) * st.sine(1, 180.0, fs) * fall(t, 0.06);
    let n = st.noise(WIRES) * rise(t, 0.0005) * fall(t, 0.1);
    let dark = st.band[0].lp(n);
    let dark = st.band[1].lp(dark) + 0.8 * st.band[2].bp(n);
    ring * 0.5 + dark * 1.1
}

/// Wires and nothing much else: noise through a high-pass at 3 kHz and a
/// resonance at 7 kHz under an 11 kHz roll-off, a snap in front, and a
/// short body at 227 Hz underneath.
fn snappy(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(11_000.0, 0.707, fs);
        st.band[2].set(7_000.0, 2.0, fs);
        st.band[3].set(5_000.0, 0.707, fs);
        st.band[4].set(700.0, 1.0, fs);
    }
    let n = st.pink(WIRES) * rise(t, 0.0004) * if t < 0.02 { 1.0 } else { fall(t - 0.02, 0.09) };
    let high = st.band[0].hp(n);
    let wires = st.band[1].lp(high) + 0.7 * st.band[2].bp(n) + 0.5 * st.band[4].bp(n);
    let snap = st.band[3].hp(st.noise(CRACK) * (-t / 0.002).exp());
    let body = st.sine(0, 227.0, fs) * fall(t, 0.06);
    wires * 2.5 + snap * 0.05 + body * 1.0
}

/// The physics: two batter-head modes, struck, drive a set of wires that
/// bounce against the bottom head and land — the buzz is the landings, not
/// an envelope on noise — band-passed to the wires' 3 kHz.
fn live_wires(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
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

/// A snare stacked with a clap, the way the era's producers fattened a
/// backbeat: body, wires, and two hands landing 8 and 17 ms behind the stick.
fn stacked(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HANDS_AT: [f64; 3] = [0.0, 0.008, 0.017];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_500.0, 0.7, fs);
        st.band[1].set(2_000.0, 1.4, fs);
        st.band[2].set(6_500.0, 1.0, fs);
        st.band[3].set(10_000.0, 0.707, fs);
    }
    let settle = 1.0 + 0.05 * (-t / 0.006).exp();
    let body = st.sine(0, 347.0 * settle, fs) * fall(t, 0.07);
    let n = st.pink(WIRES) * rise(t, 0.0004) * fall(t, 0.13);
    let wires = st.band[0].bp(n) + 0.4 * st.band[2].bp(n);
    let hands = st.band[1].bp(st.noise(HANDS)) * bursts(t, &HANDS_AT, 0.003);
    st.band[3].lp(body * 0.4 + wires * 3.0 + hands * 0.7)
}

/// A snare through a compressor that clamps the hit and lets the tail come
/// up: three low head modes and a woody rim mode at 1.1 kHz, wires, and the
/// gain riding on an envelope follower.
fn squeezed(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_100.0, 6.0, fs);
        st.band[1].set(2_500.0, 0.6, fs);
    }
    let head = (st.sine(0, 223.0, fs) + 0.6 * st.sine(1, 340.0, fs) + 0.3 * st.sine(2, 90.0, fs)) * fall(t, 0.09);
    let rim = st.band[0].bp(pulse(t, 0.0005) * 40.0);
    let pink = st.pink(WIRES);
    let wires = st.band[1].bp(pink) * fall(t, 0.14);
    let x = head * 0.5 + rim * 0.03 + wires * 3.0;
    // An instant attack, a 60 ms release, a heavy ratio.
    st.compress(x, 0.0, 0.06, 6.0, 3.0, fs)
}

/// The wires as four bands of noise, each with its own decay — the top
/// lasting longest, as a loose set of wires does — over a short 197 Hz
/// body, cut where the sample ended.
fn sizzle(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const SPLIT: [(f64, f64, f64); 4] = [(800.0, 0.08, 2.5), (3_000.0, 0.12, 0.8), (6_000.0, 0.16, 1.0), (9_000.0, 0.18, 0.5)];
    let st = &mut v.studio;
    if st.n == 0 {
        for (k, &(hz, _, _)) in SPLIT.iter().enumerate() {
            st.band[k].set(hz, 1.4, fs);
        }
    }
    let n = st.noise(WIRES) * rise(t, 0.0005);
    let mut wires = 0.0;
    for (k, &(_, decay, gain)) in SPLIT.iter().enumerate() {
        wires += st.band[k].bp(n) * fall(t, decay) * gain;
    }
    let body = st.sine(0, 197.0 * (1.0 + 0.06 * (-t / 0.005).exp()), fs) * fall(t, 0.07);
    (wires * 1.3 + body * 1.0) * trim(t, 0.16, 0.03)
}

/// A short dry snare sent to a bright plate: the hit dark and quick, the
/// plate's tail brighter and longer than the drum.
fn plate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.era.room.tune(&PLATE, fs);
        v.studio.band[0].set(2_200.0, 0.8, fs);
        v.studio.band[1].set(5_000.0, 0.707, fs);
        v.studio.band[2].set(600.0, 1.2, fs);
    }
    let st = &mut v.studio;
    let body = st.sine(0, 227.0 * (1.0 + 0.05 * (-t / 0.005).exp()), fs) * fall(t, 0.06);
    let n = st.pink(WIRES) * rise(t, 0.0005) * fall(t, 0.1);
    let dry = body * 0.5 + st.band[0].bp(n) * 2.5 + st.band[2].bp(n) * 2.0;
    let send = st.band[1].hp(dry);
    dry + v.era.room.tick(send) * 1.6
}

/// Tuned down until it is nearly a tom: a 219 Hz body and its 1.5 partial
/// falling from a bend, driven, with a soft stick and wires only below
/// 4 kHz.
fn deep_tom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 0.707, fs);
        st.band[1].set(600.0, 0.707, fs);
    }
    let bend = 1.0 + 0.18 * (-t / 0.012).exp();
    let body = (st.sine(0, 219.0 * bend, fs) + 0.4 * st.sine(1, 330.0 * bend, fs)) * rise(t, 0.002) * fall(t, 0.18);
    let pink = st.pink(WIRES);
    let high = st.band[1].hp(pink);
    let wires = st.band[0].lp(high) * rise(t, 0.003) * fall(t, 0.18);
    warm(body * 0.9 + wires * 3.0, 1.5)
}

/// The room mics and hardly any close mic: the stick's crack, then walls and
/// a tail, the drum softened by distance and the sample cut as the room
/// goes.
fn far_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.era.room.tune(&FAR_ROOM, fs);
        v.studio.band[0].set(1_000.0, 0.707, fs);
        v.studio.band[1].set(5_000.0, 1.0, fs);
    }
    let st = &mut v.studio;
    let body = st.sine(0, 268.0, fs) * fall(t, 0.08);
    let n = st.pink(WIRES) * fall(t, 0.1);
    let close = body * 0.4 + st.band[0].hp(n) * 2.5;
    let crack = st.band[1].bp(st.noise(CRACK) * (-t / 0.001).exp());
    (close * 0.08 + crack * 0.02 + v.era.room.tick(close) * 1.2) * trim(t, 0.23, 0.04)
}
