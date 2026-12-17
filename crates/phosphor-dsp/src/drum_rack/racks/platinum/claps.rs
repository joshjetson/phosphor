//! The claps, C6 to B6: a tight dark one at the bottom, a clap in a hall at
//! the top.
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
pub(super) const CLAPS: [Sound; 12] = [
    Sound { name: "tight-dark", play: tight_dark, drive: 3.4, length: 0.099 },
    Sound { name: "four-hands", play: four_hands, drive: 2.1, length: 0.09 },
    Sound { name: "palm-body", play: palm_body, drive: 2.4, length: 0.13 },
    Sound { name: "bright-snap", play: bright_snap, drive: 0.5, length: 0.13 },
    Sound { name: "squashed", play: squashed, drive: 9.0, length: 0.15 },
    Sound { name: "classic", play: classic, drive: 2.2, length: 0.13 },
    Sound { name: "warm-room", play: warm_room, drive: 3.0, length: 0.2 },
    Sound { name: "flutter", play: flutter, drive: 2.2, length: 0.15 },
    Sound { name: "layered", play: layered, drive: 0.95, length: 0.21 },
    Sound { name: "flam-plate", play: flam_plate, drive: 3.0, length: 0.25 },
    Sound { name: "dark-plate", play: dark_plate, drive: 6.0, length: 0.36 },
    Sound { name: "hall", play: hall, drive: 4.8, length: 0.53 },
];

const HANDS: u64 = 31;
const TAIL: u64 = 32;
const PALM: u64 = 33;
const AIR: u64 = 34;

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
