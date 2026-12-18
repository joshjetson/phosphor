//! The finger snaps, three keys: a dry snap at the bottom, one in a bright
//! plate at the top.
//!
//! A snap is not a clap. It is one finger: the thumb slipping off it with a
//! faint rasp, then the finger striking the palm, whose cupped air rings
//! for a moment. The three differ in which of those is heard — the double
//! strike, the palm's cavity, the space round it.

use super::super::super::*;
use super::super::room::Space;
use super::super::shapes::rise;
use super::stage::after;
use super::Sound;

/// The kit's clap: the snap nearest the middle of all the references.
pub(super) const TYPICAL: &str = "palm-snap";

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 3] = [
    Sound { name: "dry-snap", play: dry_snap, drive: 0.7, length: 0.066 },
    Sound { name: "palm-snap", play: palm_snap, drive: 0.6, length: 0.149 },
    Sound { name: "plate-snap", play: plate_snap, drive: 2.0, length: 0.257 },
];

const SLIP: u64 = 71;
const CRACK: u64 = 72;
const SIZZLE: u64 = 73;

/// A small bright plate, all tail, for the last snap.
const PLATE: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.008,
    rt60: 0.5,
    damp: 14_000.0,
    size: 0.9,
    early: 0.0,
    tail: 0.6,
};

/// The thumb's rasp, high and faint, from the moment the hand moves until
/// the finger lands at `at`.
fn slip(st: &mut super::stage::Studio, t: f64, at: f64, level: f64) -> f64 {
    let rasp = st.band[0].bp(st.noise(SLIP));
    rasp * rise(t + 0.002, at) * if t < at { level } else { 0.0 }
}

/// The two strikes of one snap: the thumb's rasp, then 15 ms later the
/// finger's crack through a 2.2 kHz knuckle band with its sizzle at
/// 6.5 kHz, the crack itself doubled as the finger bounces off the palm —
/// gone in 70 ms.
fn dry_snap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: f64 = 0.015;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_000.0, 2.0, fs);
        st.band[1].set(2_200.0, 1.2, fs);
        st.band[2].set(6_500.0, 1.0, fs);
    }
    let rasp = slip(st, t, AT, 0.03);
    let strikes = after(t, AT, 0.04) + 0.6 * after(t, AT + 0.022, 0.03);
    let n = st.noise(CRACK) * strikes;
    let sizzle = st.band[2].bp(st.noise(SIZZLE)) * strikes;
    rasp + st.band[1].bp(n) * 1.9 + sizzle * 0.6
}

/// The palm's cavity: a crack of noise into two resonances of cupped air,
/// 2.65 and 4.2 kHz at a Q of eight, swept down a little as the hand
/// closes, ringing on for a tenth of a second — the hollow, tonal snap.
fn palm_snap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: f64 = 0.027;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_500.0, 2.0, fs);
        st.band[1].set(6_500.0, 1.2, fs);
    }
    let rasp = slip(st, t, AT, 0.1);
    let close = 1.0 + 0.08 * (-(t - AT).max(0.0) / 0.01).exp();
    let n = st.noise(CRACK) * (after(t, AT, 0.012) + 0.25 * after(t, AT, 0.12));
    let low = st.sweep[0].bandpass(n, 2_650.0 * close, 8.0, fs);
    let high = st.sweep[1].bandpass(n, 4_200.0 * close, 8.0, fs);
    let air = st.band[1].bp(n) * 1.5;
    rasp + (low + high * 0.6 + air) * 2.0
}

/// A snap sent to a bright plate: the crack itself is short and mostly air
/// above 6 kHz, and the plate's tail — damped only past 14 kHz — is what
/// lasts.
fn plate_snap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const AT: f64 = 0.016;
    if v.studio.n == 0 {
        v.era.room.tune(&PLATE, fs);
        v.studio.band[0].set(7_000.0, 2.0, fs);
        v.studio.band[1].set(2_800.0, 1.4, fs);
        v.studio.band[2].set(6_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let rasp = slip(st, t, AT, 0.03);
    let n = st.noise(CRACK) * after(t, AT, 0.03);
    let air = st.band[2].hp(st.tilted(SIZZLE)) * after(t, AT, 0.04);
    let dry = rasp + st.band[1].bp(n) + air * 0.6;
    dry + v.era.room.tick(dry) * 0.9
}
