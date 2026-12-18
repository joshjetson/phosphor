//! The rims, seven keys: a dry click of stick on hoop at the bottom, a rim
//! left ringing in a room at the top.
//!
//! A rim sound is a stick meeting metal and wood at once, and the characters
//! differ in which of those answers: the hoop's few stiff modes, the shell's
//! hollow, the head under it, the stick's own knock. Each recipe here is one
//! of those, not one click at several filters.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, unit_area, warm};
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 7] = [
    Sound { name: "hoop-click", play: hoop_click, drive: 3.0, length: 0.073 },
    Sound { name: "stick-knock", play: stick_knock, drive: 0.3, length: 0.059 },
    Sound { name: "bright-rim", play: bright_rim, drive: 1.0, length: 0.069 },
    Sound { name: "hollow-shell", play: hollow_shell, drive: 1.2, length: 0.081 },
    Sound { name: "deep-rim", play: deep_rim, drive: 1.0, length: 0.077 },
    Sound { name: "ringing-hoop", play: ringing_hoop, drive: 2.0, length: 0.158 },
    Sound { name: "room-rim", play: room_rim, drive: 1.0, length: 0.15 },
];

/// The rim the kit names: the one nearest the middle of all its references,
/// and the nearest of the seven to most of them.
pub(super) const TYPICAL: &str = "hoop-click";

const CLICK: u64 = 61;
const WOOD: u64 = 62;
const CRACK: u64 = 63;

/// The room-rim's room: a small bright room close round the drum.
const ROOM: Space = Space {
    taps: [(3.0, 0.55), (6.5, 0.45), (9.0, 0.35), (13.0, 0.25), (1.0, 0.0)],
    predelay: 0.0,
    rt60: 0.25,
    damp: 6_000.0,
    size: 0.7,
    early: 0.5,
    tail: 0.45,
};

/// Stick on hoop and little else: three stiff, inharmonic modes of a steel
/// ring from 1 kHz struck by a hard tip, inside the broad crack of the
/// stick itself — the shortest rim there is.
fn hoop_click(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HOOP: [(f64, f64, f64); 3] = [(1_070.0, 0.035, 1.0), (1_830.0, 0.025, 0.7), (2_790.0, 0.02, 0.5)];
    const TIP: f64 = 0.0003;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in HOOP.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_500.0, 0.8, fs);
        v.studio.band[1].set(6_500.0, 1.0, fs);
        v.studio.band[2].set(550.0, 1.5, fs);
    }
    let (hoop, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    let n = st.noise(CRACK) * (-t / 0.006).exp();
    let crack = st.band[0].bp(n) + st.band[1].bp(n) * 0.15 + st.band[2].bp(n) * 3.0;
    hoop * 0.2 + crack * 1.2
}

/// The stick laid across the head and knocked: the tip's tap, then a
/// wooden thud swept down from 900 Hz to the head's 625 as the stick
/// settles, against the stick's own knock ringing on at 1.33 kHz — two
/// pitches, one in each hand, and nothing above 4 kHz.
fn stick_knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_330.0, 60.0, fs);
        st.band[1].set(4_000.0, 0.707, fs);
    }
    let strike = pulse(t, 0.0005);
    let head = 625.0 + 275.0 * (-t / 0.004).exp();
    let thud = st.sine(0, head, fs) * rise(t, 0.0005) * fall(t, 0.07);
    let knock = st.band[0].bp(strike);
    st.band[1].lp(strike * 2.0 + thud + knock * 0.15)
}

/// Phase modulation, metal on metal: a 1 kHz carrier bent by a partner at
/// 2.37 times it whose index falls away in 8 ms, so the hit is a bright
/// clang that settles to a plain ping, under a long fizz of the stick's tip
/// at 3 and 7 kHz.
fn bright_rim(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_000.0, 1.0, fs);
        st.band[1].set(3_000.0, 0.6, fs);
    }
    let index = 0.4 + 2.6 * (-t / 0.008).exp();
    let modulator = st.sine(1, 1_012.0 * 2.37, fs) * index;
    let p = st.ramp(0, 1_012.0, fs);
    let ping = (std::f64::consts::TAU * p + modulator).sin() * rise(t, 0.0002) * fall(t, 0.09);
    let n = st.noise(CLICK);
    let fizz = (st.band[0].bp(n) + st.band[1].bp(n)) * fall(t, 0.05);
    ping * 0.25 + fizz * 1.5
}

/// The shell's hollow: a click fed into a comb tuned to 811 Hz, darkened on
/// every pass so it rings down into the 595 Hz cavity under it — a short
/// tube of air in the drum — under the stick's bright tick.
fn hollow_shell(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(595.0, 6.0, fs);
        st.band[1].set(6_000.0, 0.707, fs);
        st.band[2].set(5_000.0, 0.707, fs);
        st.band[3].set(6_000.0, 0.707, fs);
    }
    let click = st.band[1].lp(st.noise(WOOD) * (-t / 0.003).exp());
    // Feedback through the comb, held in s[0]: the shell's air.
    let comb = st.delay(click + st.s[0] * 0.93, fs / 811.0);
    st.s[0] = st.band[2].lp(comb);
    let cavity = st.band[0].bp(comb) * fall(t, 0.1);
    let tick = st.band[3].hp(st.noise(CLICK)) * (-t / 0.002).exp();
    comb * 0.8 + cavity * 2.0 + tick * 3.0
}

/// A rimshot with the whole drum in it, and no one pitch: the hand's thump
/// at 50 Hz, the shell's air round 110, the head falling from 540 to 210 Hz
/// under a 17 ms swell, and the rim's broad crack over everything.
fn deep_rim(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.6, fs);
        st.band[1].set(110.0, 2.0, fs);
        st.band[2].set(600.0, 1.0, fs);
    }
    let pitch = 210.0 + 330.0 * (-t / 0.012).exp();
    let head = st.sine(0, pitch, fs) * rise(t, 0.003) * fall(t, 0.1);
    let thump = st.sine(1, 50.0, fs) * rise(t, 0.017) * fall(t, 0.12);
    let shell = st.band[1].bp(st.noise(WOOD)) * rise(t, 0.017) * fall(t, 0.1);
    let n = st.noise(CLICK) * (-t / 0.004).exp();
    let crack = st.band[0].bp(n) + st.band[2].bp(n);
    warm(head * 0.1 + thump * 0.07 + shell * 0.7 + crack * 8.0, 1.3)
}

/// The hoop left ringing: a wooden knock at 1 kHz first, then six stiff high
/// modes from 2.8 to 9 kHz that outlast it, so the sound gets brighter as it
/// goes — the ring is all that is left.
fn ringing_hoop(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const RING: [(f64, f64, f64); 6] = [
        (2_797.0, 0.09, 1.0),
        (3_960.0, 0.08, 0.8),
        (5_310.0, 0.075, 1.0),
        (6_520.0, 0.07, 1.0),
        (7_830.0, 0.06, 1.0),
        (9_140.0, 0.05, 0.9),
    ];
    const TIP: f64 = 0.0002;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in RING.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(1_019.0, 3.0, fs);
        v.studio.band[1].set(7_000.0, 0.707, fs);
    }
    let (ring, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    let n = st.noise(WOOD) * (-t / 0.003).exp();
    let knock = st.band[0].bp(n) * 10.0 + st.band[1].hp(n) * 3.0;
    ring * 0.12 + knock
}

/// A soft rim in a small room: a brushed stroke swelling in over 20 ms
/// rings two wooden modes, 1.04 kHz fading fast and 736 Hz holding on, and
/// the room carries it out — the gentlest rim, and the longest.
fn room_rim(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.bank.set(0, 1_043.0, 0.04, 1.0, 0.6, 0.0, fs);
        v.bank.set(1, 736.0, 0.09, 1.0, 1.0, 0.0, fs);
        v.era.room.tune(&ROOM, fs);
        v.studio.band[0].set(1_800.0, 0.7, fs);
    }
    let stroke = v.studio.noise(CLICK) * rise(t, 0.02) * fall(t, 0.06);
    let (wood, _) = v.bank.tick(stroke);
    let st = &mut v.studio;
    let brush = st.band[0].bp(stroke) * 6.0;
    let dry = wood * 0.1 + brush;
    dry + v.era.room.tick(dry) * 0.8
}
