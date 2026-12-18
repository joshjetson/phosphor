//! The claps, twenty-one keys from C#4: a tight dark one at the bottom, a
//! clap in a hall at the top.
//!
//! A clap is a handful of hands landing a few milliseconds apart and the
//! room answering them. The characters differ in how many hands, how far
//! apart, what colour each one is, and what the room was — so each recipe
//! here is a different crowd in a different space.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{after, bursts, trim};
use super::Sound;

#[rustfmt::skip]
pub(super) const CLAPS: [Sound; 21] = [
    Sound { name: "tight-dark", play: tight_dark, drive: 3.4, length: 0.099 },
    Sound { name: "muffled", play: muffled, drive: 2.0, length: 0.085 },
    Sound { name: "saw-gate", play: saw_gate, drive: 2.2, length: 0.073 },
    Sound { name: "four-hands", play: four_hands, drive: 2.1, length: 0.09 },
    Sound { name: "crushed", play: crushed, drive: 2.0, length: 0.093 },
    Sound { name: "palm-body", play: palm_body, drive: 2.4, length: 0.13 },
    Sound { name: "bright-snap", play: bright_snap, drive: 0.5, length: 0.13 },
    Sound { name: "squashed", play: squashed, drive: 9.0, length: 0.15 },
    Sound { name: "crowd", play: crowd, drive: 2.0, length: 0.15 },
    Sound { name: "classic", play: classic, drive: 2.2, length: 0.13 },
    Sound { name: "cupped", play: cupped, drive: 2.0, length: 0.14 },
    Sound { name: "warm-room", play: warm_room, drive: 3.0, length: 0.2 },
    Sound { name: "flutter", play: flutter, drive: 2.2, length: 0.15 },
    Sound { name: "diffused", play: diffused, drive: 3.4, length: 0.17 },
    Sound { name: "layered", play: layered, drive: 0.95, length: 0.21 },
    Sound { name: "closing-tail", play: closing_tail, drive: 4.0, length: 0.24 },
    Sound { name: "breath", play: breath, drive: 2.3, length: 0.22 },
    Sound { name: "flam-plate", play: flam_plate, drive: 3.0, length: 0.25 },
    Sound { name: "rising", play: rising, drive: 2.0, length: 0.24 },
    Sound { name: "dark-plate", play: dark_plate, drive: 6.0, length: 0.36 },
    Sound { name: "hall", play: hall, drive: 4.8, length: 0.53 },
];

const HANDS: u64 = 31;
const TAIL: u64 = 32;
const PALM: u64 = 33;
const AIR: u64 = 34;
const WHEN: u64 = 35;
const SIZE: u64 = 36;
const TICK: u64 = 37;

/// A small warm room: four walls close by and a short tail.
const SMALL_ROOM: Space = Space {
    taps: [(4.0, 0.6), (7.5, 0.5), (11.0, 0.4), (16.0, 0.3), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.4,
    damp: 5_000.0,
    size: 0.8,
    early: 0.5,
    tail: 0.5,
};

/// A medium plate for the flammed clap.
const FLAM_PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.01,
    rt60: 0.45,
    damp: 6_000.0,
    size: 1.2,
    early: 0.0,
    tail: 0.55,
};

/// A dark plate, its top damped away.
const DARK_PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.006,
    rt60: 0.6,
    damp: 4_000.0,
    size: 1.3,
    early: 0.0,
    tail: 0.7,
};

/// A hall: distant walls and a long, bright tail after 20 ms.
const HALL: Space = Space {
    taps: [(17.0, 0.5), (23.0, 0.45), (31.0, 0.4), (38.0, 0.35), (1.0, 0.0)],
    predelay: 0.02,
    rt60: 0.8,
    damp: 9_000.0,
    size: 1.37,
    early: 0.35,
    tail: 0.8,
};

/// Three hands 7 ms apart, one colour, under 4 kHz, and gone.
fn tight_dark(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.007, 0.014];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_000.0, 1.0, fs);
        st.band[1].set(4_000.0, 0.707, fs);
    }
    let env = bursts(t, &AT, 0.0025) + 0.9 * after(t, 0.014, 0.07);
    let x = st.band[0].bp(st.noise(HANDS)) * env;
    st.band[1].lp(x) * 1.6
}

/// Four different hands, each its own colour — one bright, one dull, two
/// between — landing 5, 11 and 18 ms after the first.
fn four_hands(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HANDS_AT: [(f64, f64, f64); 4] = [(0.0, 1_800.0, 1.0), (0.005, 2_600.0, 0.9), (0.011, 3_400.0, 0.8), (0.018, 1_400.0, 1.0)];
    let st = &mut v.studio;
    if st.n == 0 {
        for (k, &(_, hz, _)) in HANDS_AT.iter().enumerate() {
            st.band[k].set(hz, 1.5, fs);
        }
    }
    let mut x = 0.0;
    for (k, &(at, _, gain)) in HANDS_AT.iter().enumerate() {
        // The last hand is the one that rings on.
        let decay = if k == 3 { 0.07 } else { 0.012 };
        x += st.band[k].bp(st.noise(HANDS + k as u64)) * after(t, at, decay) * gain;
    }
    x * 1.4 * trim(t, 0.085, 0.015)
}

/// Hands with the palms in them: a 231 Hz body under the clap and a low
/// thump of cupped air, so it sits between a clap and a snare.
fn palm_body(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.009, 0.019];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_100.0, 1.0, fs);
        st.band[1].set(900.0, 0.707, fs);
        st.band[2].set(150.0, 0.707, fs);
    }
    let env = bursts(t, &AT, 0.003) + 0.45 * after(t, 0.019, 0.12);
    let hands = st.band[0].bp(st.noise(HANDS)) * env;
    let cupped = st.band[1].lp(st.noise(PALM));
    let palm = st.band[2].hp(cupped) * env;
    let body = st.sine(0, 231.0 * (1.0 + 0.06 * (-t / 0.006).exp()), fs) * fall(t, 0.06);
    hands * 1.3 + palm * 1.2 + body * 0.15
}

/// Two quick strikes of bright noise and the air above them — closer to a
/// snap than a crowd, mostly over 2.5 kHz, with a little palm at 650 Hz.
fn bright_snap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 2] = [0.0, 0.006];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.707, fs);
        st.band[1].set(6_000.0, 1.5, fs);
        st.band[2].set(10_000.0, 0.707, fs);
        st.band[3].set(650.0, 2.0, fs);
    }
    let env = bursts(t, &AT, 0.003) + 0.4 * after(t, 0.006, 0.14);
    let n = st.pink(HANDS) * env;
    let snap = st.band[0].hp(n) + 0.8 * st.band[1].bp(n);
    let air = st.band[2].hp(st.noise(AIR)) * env;
    snap * 2.5 + air * 0.12 + st.band[3].bp(n) * 2.0
}

/// Five hands into a fast compressor with all its gain made back up: the
/// gaps between hands filled in, the tail pulled level with the hit.
fn squashed(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 5] = [0.0, 0.004, 0.009, 0.015, 0.022];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_200.0, 0.9, fs);
        st.band[1].set(7_000.0, 0.707, fs);
    }
    let env = bursts(t, &AT, 0.004) + 0.5 * after(t, 0.022, 0.1);
    let n = st.pink(HANDS) * env;
    let x = st.band[0].bp(n) * 3.0 + 0.6 * st.band[1].hp(n);
    st.compress(x, 0.0, 0.04, 30.0, 8.0, fs)
}

/// The classic construction: three hands close together, then a separate
/// longer breath of filtered noise that is the clap's own reverb, and a
/// touch of early reflection.
fn classic(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.008, 0.016];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_300.0, 1.1, fs);
        st.band[1].set(2_400.0, 0.8, fs);
        st.band[2].set(6_000.0, 0.707, fs);
    }
    let hands = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.0028);
    let n = st.noise(TAIL) * after(t, 0.016, 0.12);
    let tail = st.band[1].bp(n) + 0.05 * st.band[2].hp(n);
    // A reflection off a near wall, 4 ms behind.
    let x = hands * 1.2 + tail * 0.8;
    x + 0.3 * st.delay(x, 0.004 * fs)
}

/// Three hands in a small warm room: the walls arrive within 16 ms and
/// darken the sound, and a short tail follows it out.
fn warm_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.01, 0.02];
    if v.studio.n == 0 {
        v.era.room.tune(&SMALL_ROOM, fs);
        v.studio.band[0].set(1_800.0, 1.0, fs);
        v.studio.band[1].set(6_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let env = bursts(t, &AT, 0.003) + 0.3 * after(t, 0.02, 0.08);
    let dry = st.band[0].bp(st.noise(HANDS)) * env;
    let wet = v.era.room.tick(dry);
    v.studio.band[1].lp(dry + wet * 0.7) * 1.3
}

/// Hands in a hard, boxy space: a feedback echo 3.1 ms long rings off the
/// walls, a flutter you hear as a dark pitch under the clap.
fn flutter(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 4] = [0.0, 0.006, 0.013, 0.021];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_400.0, 1.0, fs);
        st.band[1].set(3_500.0, 0.707, fs);
    }
    let hands = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.003);
    let back = st.s[0];
    let echo = st.delay(hands + 0.9 * back, 0.0031 * fs);
    st.s[0] = st.band[1].lp(echo);
    hands * 0.8 + echo * 0.9
}

/// Two claps stacked: a tight layer of hands and, 5 ms behind it, a longer
/// layer of brighter noise, so the hit is a clap and the tail a snare's.
fn layered(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 4] = [0.0, 0.007, 0.012, 0.02];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 1.2, fs);
        st.band[1].set(1_500.0, 0.707, fs);
        st.band[2].set(3_000.0, 1.0, fs);
        st.band[3].set(8_000.0, 0.707, fs);
    }
    let hands = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.003);
    let second = if t >= 0.005 { rise(t - 0.005, 0.004) * fall(t - 0.005, 0.2) } else { 0.0 };
    let n = st.pink(TAIL) * second;
    let tail = st.band[1].hp(n) * 0.5 + st.band[2].bp(n);
    st.band[3].lp(hands * 1.2 + tail * 2.0)
}

/// A flam spread across 45 ms, each hand louder than the last, into a
/// medium plate: the clap builds rather than strikes.
fn flam_plate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [(f64, f64); 5] = [(0.0, 0.25), (0.009, 0.4), (0.019, 0.6), (0.031, 0.8), (0.045, 1.0)];
    if v.studio.n == 0 {
        v.era.room.tune(&FLAM_PLATE, fs);
        v.studio.band[0].set(2_200.0, 1.0, fs);
        v.studio.band[1].set(1_000.0, 0.707, fs);
    }
    let env: f64 = AT.iter().filter(|&&(at, _)| t >= at).map(|&(at, g)| g * (-(t - at) / 0.003).exp()).sum::<f64>()
        + 0.5 * after(t, 0.045, 0.12);
    let st = &mut v.studio;
    let dry = st.band[0].bp(st.noise(HANDS)) * env;
    let send = st.band[1].hp(dry);
    dry + v.era.room.tick(send) * 0.6
}

/// Hands into a dark plate whose top has been damped away: the clap's
/// colour is mostly the plate's, long and low.
fn dark_plate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.008, 0.017];
    if v.studio.n == 0 {
        v.era.room.tune(&DARK_PLATE, fs);
        v.studio.band[0].set(1_100.0, 1.0, fs);
        v.studio.band[1].set(5_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let dry = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.005);
    let wet = v.era.room.tick(dry);
    v.studio.band[1].lp(dry * 0.8 + wet * 1.0) * 1.2
}

/// A clap in a hall: walls at 17 to 38 ms and a bright tail, the dry clap
/// quieter than the room it fills.
fn hall(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 4] = [0.0, 0.006, 0.013, 0.02];
    if v.studio.n == 0 {
        v.era.room.tune(&HALL, fs);
        v.studio.band[0].set(1_400.0, 1.0, fs);
        v.studio.band[1].set(700.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let dry = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.003);
    let send = st.band[1].hp(dry);
    dry * 0.3 + v.era.room.tick(send) * 1.6
}

/// Hands through a muffling the sampler gave it: four low-passes stacked at
/// 2.6 kHz, which leave nothing at all over 5 — a clap heard through a
/// wall, short.
fn muffled(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.006, 0.013];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_600.0, 0.9, fs);
        for k in 1..5 {
            st.band[k].set(2_600.0, 0.707, fs);
        }
    }
    let env = bursts(t, &AT, 0.004) + 1.0 * after(t, 0.013, 0.07);
    let mut x = st.band[0].bp(st.noise(HANDS)) * env;
    for k in 1..5 {
        x = st.band[k].lp(x);
    }
    x * 1.6
}

/// The analogue way: one sawtooth envelope retriggered three times at
/// 105 Hz — each hand a linear fall, not a decay — opening a band of noise,
/// then a short breath, and the sample cut at 75 ms.
fn saw_gate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const RATE: f64 = 105.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_400.0, 1.1, fs);
        st.band[1].set(8_000.0, 0.707, fs);
    }
    let saw = st.ramp(0, RATE, fs);
    let hands = if t < 3.0 / RATE { 1.0 - saw } else { 0.0 };
    let env = hands + after(t, 3.0 / RATE, 0.06);
    let n = st.noise(HANDS) * env;
    let hands = st.band[0].bp(n);
    st.band[1].lp(hands) * trim(t, 0.065, 0.01)
}

/// A clap printed at a handful of bits: every sample rounded to a twelfth of
/// full scale, so the quiet end of each hand breaks into grit, and a
/// low-pass to keep the grit dark. Cut at 90 ms.
fn crushed(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.008, 0.015];
    const STEPS: f64 = 12.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_100.0, 1.0, fs);
        st.band[1].set(4_500.0, 0.707, fs);
    }
    let env = rise(t, 0.002) * (2.0 * bursts(t, &AT, 0.0025) + 0.6 * after(t, 0.015, 0.14));
    let x = st.band[0].bp(st.noise(HANDS)) * env * 3.0;
    let crushed = (x * STEPS).round() / STEPS;
    st.band[1].lp(crushed) * trim(t, 0.08, 0.015)
}

/// A crowd: hands landing at random, 1.5 to 5 ms apart for the first 26 ms,
/// each as hard as it happens to be — a different crowd on every take —
/// with the palms' low-mid thud in it, then the breath after them.
fn crowd(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.9, fs);
        st.band[1].set(3_500.0, 1.0, fs);
        st.band[2].set(10_000.0, 0.707, fs);
        st.band[3].set(600.0, 1.0, fs);
    }
    // s[0]: seconds to the next hand; s[1]: the hands' envelope.
    st.s[0] -= 1.0 / fs;
    if st.s[0] <= 0.0 && t < 0.026 {
        st.s[0] += 0.0015 + 0.0035 * st.uniform(WHEN);
        st.s[1] += 0.9 + 0.6 * st.uniform(SIZE);
    }
    st.s[1] *= (-1.0 / (0.0025 * fs)).exp();
    let env = st.s[1] + 0.35 * after(t, 0.026, 0.15);
    let n = st.noise(HANDS) * env;
    let hands = st.band[0].bp(n) + 0.3 * st.band[1].bp(n) + 0.5 * st.band[3].bp(n);
    st.band[2].lp(hands)
}

/// Cupped hands: the hollow between the palms rings, so the noise goes
/// through two formants, at 900 Hz and 2.3 kHz, as a vowel does, and a
/// low pop of the trapped air under it.
fn cupped(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.009, 0.018];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(900.0, 3.0, fs);
        st.band[1].set(2_300.0, 2.5, fs);
        st.band[2].set(1_400.0, 1.0, fs);
        st.band[3].set(4_500.0, 0.707, fs);
    }
    let env = bursts(t, &AT, 0.003) + 0.2 * after(t, 0.018, 0.13);
    let n = st.noise(HANDS) * env;
    let hollow = 0.5 * st.band[0].bp(n) + st.band[1].bp(n) + 0.5 * st.band[2].bp(n);
    let pop = st.sine(0, 189.0, fs) * bursts(t, &AT, 0.006);
    st.band[3].lp(hollow * 2.0 + pop * 0.05)
}

/// Hands into three echoes of one line, 7, 12 and 17 ms back, fed round
/// again with a little air sent in alongside: the reflections pile into a
/// dense, even tail, brighter than the hands, with no room's shape to it.
fn diffused(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.007, 0.015];
    const TAPS: [(f64, f64); 3] = [(0.0073, 0.3), (0.0119, 0.27), (0.0171, 0.23)];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(900.0, 0.5, fs);
        st.band[1].set(500.0, 0.707, fs);
        st.band[2].set(6_000.0, 0.707, fs);
        st.band[3].set(16_000.0, 0.707, fs);
    }
    let burst = bursts(t, &AT, 0.003);
    let hands = st.band[0].bp(st.noise(HANDS)) * burst;
    let air = st.band[2].hp(st.noise(AIR)) * burst;
    let echoes: f64 = TAPS.iter().map(|&(at, g)| g * st.line.read_frac(at * fs - 1.0, st.n)).sum();
    let low = st.band[1].hp(echoes);
    let back = st.band[3].lp(low);
    st.line.write(hands + air * 0.2 + back);
    hands + back * 2.5
}

/// One sharp clap and then its tail closing: noise after the hands through
/// a band that falls from 2 kHz to 500 Hz over a quarter of a second, so the
/// room goes dark as it goes quiet.
fn closing_tail(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 2] = [0.0, 0.006];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_200.0, 1.0, fs);
        st.band[1].set(5_000.0, 0.707, fs);
    }
    let hands = st.band[0].bp(st.noise(HANDS)) * bursts(t, &AT, 0.0025);
    let corner = 500.0 + 1_500.0 * (-t / 0.06).exp();
    let tail = st.sweep[0].bandpass(st.noise(TAIL), corner, 0.8, fs) * after(t, 0.006, 0.35);
    st.band[1].lp(hands + tail * 0.22)
}

/// Bright hands — a little of the noise tilted up 6 dB an octave under each
/// — and after them a long, soft breath around 2.5 kHz that outlasts them.
fn breath(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.0, 0.007, 0.014];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_200.0, 0.7, fs);
        st.band[1].set(2_500.0, 0.6, fs);
    }
    let hands = (st.band[0].bp(st.noise(HANDS)) + 0.1 * st.tilted(HANDS)) * bursts(t, &AT, 0.005);
    let tail = st.band[1].bp(st.noise(AIR)) * after(t, 0.014, 0.3);
    hands + tail * 0.2
}

/// The clap swells in rather than strikes: a tick, then a breath that rises
/// over 30 ms, the hands landing at the top of it, and the breath let go.
fn rising(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: [f64; 3] = [0.03, 0.037, 0.045];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_300.0, 1.0, fs);
        st.band[1].set(8_000.0, 1.0, fs);
    }
    let breath = if t < 0.03 { (t / 0.03).powi(2) } else { fall(t - 0.03, 0.25) };
    let env = 0.5 * breath + bursts(t, &AT, 0.003);
    let hands = st.band[0].bp(st.noise(HANDS)) * env;
    let tick = st.band[1].bp(st.noise(TICK)) * (-t / 0.0006).exp();
    hands * 1.2 + tick * 0.3
}
