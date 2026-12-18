//! The snares, C2 to C4, twenty-five keys: a tight dry crack at the bottom,
//! a distant roomy one at the top. The ones that are a struck head, rung as
//! modes, are in `snare_heads`; these are made of tones, noise and what was
//! done to them.
//!
//! A recorded snare is three things at once — the batter head's few low
//! modes, the wires buzzing against the bottom head, and the room — and the
//! characters differ in which of those the producer kept and how hard they
//! squeezed it. Each recipe below is a different answer to that, not one
//! snare at several tunings. Most of the wires are pink noise: a microphone
//! and a sampler both roll the top off, and white noise through a high-pass
//! is a synthesizer's snare, not a recording's.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::snare_heads::{coupled, live_wires, rimshot, ringing_head, soft_mallet, thud, wire_modes};
use super::stage::{after, bursts, pulse, trim, warm};
use super::Sound;

#[rustfmt::skip]
pub(super) const SNARES: [Sound; 25] = [
    Sound { name: "tight-crack", play: tight_crack, drive: 0.42, length: 0.058 },
    Sound { name: "clipped", play: clipped, drive: 1.0, length: 0.095 },
    Sound { name: "thud", play: thud, drive: 0.22, length: 0.087 },
    Sound { name: "swept", play: swept, drive: 1.0, length: 0.11 },
    Sound { name: "resonant", play: resonant, drive: 1.0, length: 0.1 },
    Sound { name: "fat-comb", play: fat_comb, drive: 2.15, length: 0.14 },
    Sound { name: "dark-ring", play: dark_ring, drive: 1.25, length: 0.1 },
    Sound { name: "fm-wood", play: fm_wood, drive: 1.0, length: 0.12 },
    Sound { name: "snappy", play: snappy, drive: 0.47, length: 0.11 },
    Sound { name: "rimshot", play: rimshot, drive: 1.0, length: 0.165 },
    Sound { name: "live-wires", play: live_wires, drive: 0.5, length: 0.064 },
    Sound { name: "coupled", play: coupled, drive: 1.0, length: 0.11 },
    Sound { name: "noise-fm", play: noise_fm, drive: 1.0, length: 0.14 },
    Sound { name: "stacked", play: stacked, drive: 0.9, length: 0.14 },
    Sound { name: "gated", play: gated, drive: 1.0, length: 0.13 },
    Sound { name: "squeezed", play: squeezed, drive: 3.0, length: 0.19 },
    Sound { name: "ringing-head", play: ringing_head, drive: 1.0, length: 0.19 },
    Sound { name: "spring", play: spring, drive: 1.0, length: 0.14 },
    Sound { name: "wire-modes", play: wire_modes, drive: 1.0, length: 0.15 },
    Sound { name: "sizzle", play: sizzle, drive: 0.7, length: 0.17 },
    Sound { name: "plate", play: plate, drive: 1.6, length: 0.22 },
    Sound { name: "soft-mallet", play: soft_mallet, drive: 1.0, length: 0.21 },
    Sound { name: "bright-layer", play: bright_layer, drive: 1.0, length: 0.22 },
    Sound { name: "deep-tom", play: deep_tom, drive: 0.9, length: 0.24 },
    Sound { name: "far-room", play: far_room, drive: 0.86, length: 0.26 },
];

// Noise tags, shared with `snare_heads` so that no two layers in the family
// read the same noise.
pub(super) const WIRES: u64 = 21;
pub(super) const CRACK: u64 = 22;
const BODY: u64 = 23;
const HANDS: u64 = 24;
pub(super) const AIR: u64 = 25;
pub(super) const BUZZ: u64 = 26;
const HISS: u64 = 27;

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

/// Head and wires summed and clipped hard, the way a snare was printed
/// through a converter run into the red: dense in the mids, dull above
/// 4 kHz where the sampler's filter took it, gone in 80 ms.
fn clipped(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_800.0, 0.9, fs);
        st.band[1].set(4_000.0, 0.707, fs);
        st.band[2].set(4_000.0, 0.707, fs);
    }
    let body = st.sine(0, 359.0 * (1.0 + 0.05 * (-t / 0.004).exp()), fs) * fall(t, 0.06);
    let n = st.noise(WIRES) * fall(t, 0.08);
    let x = (body * 0.8 + st.band[0].bp(n) * 3.0).clamp(-0.5, 0.5) * 2.0;
    let once = st.band[1].lp(x);
    st.band[2].lp(once)
}

/// The wires through a band that sweeps down from 2.8 kHz to 1.8 in 30 ms —
/// a snare that snaps and settles into its mids — on a 251 Hz body.
fn swept(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(10_000.0, 0.707, fs);
    }
    let corner = 1_800.0 + 1_000.0 * (-t / 0.012).exp();
    let n = st.noise(WIRES) * rise(t, 0.0004) * (0.7 + 0.3 * (-t / 0.006).exp()) * fall(t, 0.1);
    let wires = st.sweep[0].bandpass(n, corner, 1.2, fs);
    let body = st.sine(0, 251.0 * (1.0 + 0.06 * (-t / 0.004).exp()), fs) * fall(t, 0.06);
    st.band[0].lp(wires * 3.0 + body * 0.3)
}

/// The body is noise through a resonance at 199 Hz so narrow that it rings
/// as a pitch — a tone with grain in it, fatter than a sine — under wires
/// that open a few milliseconds behind the stick, so the hit starts dark and
/// brightens.
fn resonant(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(199.0, 8.0, fs);
        st.band[1].set(2_500.0, 0.7, fs);
        st.band[2].set(7_000.0, 0.8, fs);
        st.band[3].set(9_000.0, 0.707, fs);
    }
    let body = st.band[0].bp(st.noise(BODY) * fall(t, 0.03));
    let pink = st.pink(WIRES) * after(t, 0.004, 0.09);
    let wires = st.band[1].bp(pink) + 0.5 * st.band[2].bp(pink);
    st.band[3].lp(body * 8.0 + wires * 4.0)
}

/// The body as two-operator FM: a 383 Hz carrier under a modulator at 2.76
/// times it, the index falling from four to under one — the knock of wood
/// more than skin — with a little wire noise in the mids.
fn fm_wood(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const CARRIER: f64 = 383.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_800.0, 0.9, fs);
    }
    let index = 0.8 + 3.5 * (-t / 0.01).exp();
    let modulator = st.sine(1, CARRIER * 2.76, fs) * index;
    let p = st.ramp(0, CARRIER, fs);
    let body = (std::f64::consts::TAU * p + modulator).sin() * fall(t, 0.1);
    let pink = st.pink(WIRES);
    let wires = st.band[0].bp(pink) * fall(t, 0.1);
    body * 0.6 + wires * 5.0
}

/// The wires as frequency modulation by noise: a 5 kHz sine whose pitch is
/// thrown about by low-passed noise, which spreads it into a bright band of
/// hiss with a centre to it, over a 212 Hz body that drops as it is struck.
fn noise_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 0.707, fs);
        st.band[1].set(400.0, 0.707, fs);
    }
    let wobble = st.band[0].lp(st.noise(WIRES)) * 12_000.0;
    let wires = st.sine(1, 5_000.0 + wobble, fs) * rise(t, 0.003) * fall(t, 0.13);
    let body = st.sine(0, 212.0 * (1.0 + 0.07 * (-t / 0.005).exp()), fs) * fall(t, 0.07);
    st.band[1].hp(wires) + body
}

/// The gated snare: a long, open snare — head ringing, wires, and the kick
/// mic's thump under it — pushed hard into tape so its tail stands level
/// with its hit, then a noise gate that holds it 120 ms and shuts in 15.
fn gated(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.8, fs);
        st.band[1].set(4_000.0, 1.0, fs);
        st.band[2].set(90.0, 1.0, fs);
    }
    let settle = 1.0 + 0.05 * (-t / 0.005).exp();
    let head = st.sine(0, 232.0 * settle, fs) * fall(t, 0.3) + 0.5 * st.sine(1, 371.0 * settle, fs) * fall(t, 0.2);
    let n = st.pink(WIRES) * rise(t, 0.0005) * fall(t, 0.4);
    let thump = st.band[2].bp(st.noise(BODY)) * fall(t, 0.15);
    let x = head * 0.3 + st.band[0].bp(n) * 2.0 + st.band[1].bp(n) + thump * 4.0;
    warm(x, 2.0) * trim(t, 0.12, 0.015)
}

/// A dark, dry snare with its wires sent to a spring: three all-passes smear
/// the send into a chirp, as a spring's coils disperse what goes in, and it
/// comes back every 19 ms through a high-pass, so the tail is a bright
/// metallic flutter that outlasts the drum.
fn spring(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const SMEAR: f64 = 0.6;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_000.0, 0.8, fs);
        st.band[1].set(3_000.0, 0.707, fs);
    }
    let body = st.sine(0, 213.0 * (1.0 + 0.06 * (-t / 0.005).exp()), fs) * fall(t, 0.07);
    let n = st.noise(WIRES) * rise(t, 0.0004) * fall(t, 0.08);
    let wires = st.band[0].bp(n);
    let dry = body * 0.4 + wires * 2.0;
    let echo = st.band[1].hp(st.line.read_frac(0.019 * fs - 1.0, st.n));
    let mut x = wires + n * 0.6 + 0.55 * echo;
    // s[2k]: stage k's last input; s[2k + 1]: its last output.
    for k in 0..3 {
        let y = SMEAR * x + st.s[2 * k] - SMEAR * st.s[2 * k + 1];
        st.s[2 * k] = x;
        st.s[2 * k + 1] = y;
        x = y;
    }
    st.line.write(x);
    dry + echo
}

/// A snare and a hiss layered: a short 205 Hz body and, laid over it,
/// noise tilted up so nearly all of it is above 5 kHz, held 170 ms and
/// faded.
fn bright_layer(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.707, fs);
        st.band[1].set(8_000.0, 0.707, fs);
    }
    let hiss = st.band[0].hp(st.tilted(HISS)) * rise(t, 0.0005) * fall(t, 0.35) * trim(t, 0.17, 0.08);
    let body = st.sine(0, 205.0 * (1.0 + 0.06 * (-t / 0.005).exp()), fs) * fall(t, 0.08);
    st.band[1].lp(hiss) + body * 0.8
}
