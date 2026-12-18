//! The chimes, six keys: a quick swipe across a bar tree at the bottom, a
//! slow crescendo down a tree of nested bells at the top.
//!
//! A chime is many bars, and the bars are not struck together: a finger
//! drags across them, the wind knocks them into each other, a beater walks
//! down a tree of bells. So every chime here is a bank of bars, each struck
//! on its own at its own time by [`ModalBank::strike`], with the touch of
//! whatever struck it on top — what differs from one chime to the next is
//! the bars themselves and the hand or wind that plays them. The bank is the
//! only per-sample cost; a strike is one add per mode it reaches.
//!
//! [`ModalBank::strike`]: super::super::acoustic::ModalBank::strike

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::Studio;
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 6] = [
    Sound { name: "swipe", play: swipe, drive: 0.4, length: 1.09 },
    Sound { name: "four-bars", play: four_bars, drive: 0.5, length: 1.29 },
    Sound { name: "wind", play: wind, drive: 0.6, length: 2.56 },
    Sound { name: "bowed-bells", play: bowed_bells, drive: 0.45, length: 2.43 },
    Sound { name: "glissando", play: glissando, drive: 0.55, length: 4.08 },
    Sound { name: "bell-tree", play: bell_tree, drive: 0.45, length: 4.43 },
];

const WHEN: u64 = 91;
const WHICH: u64 = 92;
const HOW: u64 = 93;
const KNOCK: u64 = 94;
const BOW: u64 = 95;
const TOUCH: u64 = 96;

/// The next strike of a run, if one falls on this sample: `s[0]` holds when
/// it falls and `s[1]` how many have, both cleared when the hit starts.
fn due(st: &Studio, t: f64, total: usize) -> Option<usize> {
    let done = st.s[1] as usize;
    (done < total && t >= st.s[0]).then_some(done)
}

/// Mark the strike that fell as played with `force`, and the next one
/// `gap` seconds on: `s[2]` keeps when the last one fell and `s[3]` how hard.
fn next(st: &mut Studio, force: f64, gap: f64) {
    st.s[2] = st.s[0];
    st.s[3] = force;
    st.s[0] += gap;
    st.s[1] += 1.0;
}

/// The touch of the last strike — finger, beater or clapper on metal — as
/// hiss above `band[0]`'s corner, falling away in `tau` seconds.
fn touch(st: &mut Studio, t: f64, tau: f64) -> f64 {
    let n = st.band[0].hp(st.noise(TOUCH));
    n * st.s[3] * (-(t - st.s[2]) / tau).exp()
}

/// A finger swept quickly down a bar tree: fourteen rods from 15.5 kHz down
/// to 9.5 kHz, each a close pair of modes, struck one after the next a few
/// milliseconds apart and a little harder as the finger gathers speed.
fn swipe(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const RODS: usize = 14;
    if v.studio.n == 0 {
        for k in 0..RODS {
            let hz = 15_500.0 * (9_500.0f64 / 15_500.0).powf(k as f64 / (RODS - 1) as f64);
            v.bank.set(2 * k, hz, 0.5, 1.0, 1.0, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0019, 0.45, 1.0, 0.6, 0.0, fs);
        }
        v.studio.band[0].set(7_000.0, 0.707, fs);
    }
    while let Some(k) = due(&v.studio, t, RODS) {
        let force = 0.6 + 0.4 * k as f64 / RODS as f64;
        v.bank.strike(2 * k, force);
        v.bank.strike(2 * k + 1, force);
        let gap = 0.0085 * (1.0 - 0.03 * k as f64) * (0.8 + 0.4 * v.studio.uniform(WHEN));
        next(&mut v.studio, force, gap);
    }
    let (rods, _) = v.bank.tick(0.0);
    rods * 0.2 + touch(&mut v.studio, t, 0.0012) * 1.5
}

/// Four chime bars struck by hand in a loose figure: free bars, whose
/// second partial at 2.76 times the first carries the sound, a step or two
/// apart in pitch, the four strikes uneven in time and weight.
fn four_bars(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BARS: [f64; 4] = [3_230.0, 3_620.0, 3_440.0, 3_900.0];
    const AT: [f64; 4] = [0.0, 0.12, 0.26, 0.4];
    const FORCE: [f64; 4] = [0.45, 0.7, 1.0, 0.8];
    if v.studio.n == 0 {
        for (k, &hz) in BARS.iter().enumerate() {
            v.bank.set(2 * k, hz, 0.6, 1.0, 0.25, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 2.756, 0.48, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
    }
    while let Some(k) = due(&v.studio, t, BARS.len()) {
        v.bank.strike(2 * k, FORCE[k]);
        v.bank.strike(2 * k + 1, FORCE[k]);
        let gap = AT.get(k + 1).map_or(1.0, |&at| at - AT[k]) * (0.9 + 0.2 * v.studio.uniform(WHEN));
        next(&mut v.studio, FORCE[k], gap);
    }
    let (bars, _) = v.bank.tick(0.0);
    bars * 0.35 + touch(&mut v.studio, t, 0.0015) * 0.9
}

/// Wind chimes: seven tubes, each a slightly split pair of modes, knocked
/// by the clapper in no order, at uneven gaps and strengths, with the
/// clapper's own wooden knock at each touch.
fn wind(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const TUBES: [f64; 7] = [8_790.0, 10_180.0, 11_420.0, 12_560.0, 13_510.0, 14_870.0, 16_120.0];
    const KNOCKS: usize = 7;
    if v.studio.n == 0 {
        for (k, &hz) in TUBES.iter().enumerate() {
            v.bank.set(2 * k, hz, 0.85, 1.0, 1.0, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0013, 0.8, 1.0, 0.7, 0.0, fs);
        }
        v.studio.band[0].set(6_000.0, 0.707, fs);
        v.studio.band[1].set(2_400.0, 3.0, fs);
    }
    while let Some(k) = due(&v.studio, t, KNOCKS) {
        // The first knock is the lowest tube, which is the one the clapper
        // hangs nearest; the rest fall where the wind takes it.
        let tube = ((v.studio.uniform(WHICH) * TUBES.len() as f64) as usize).min(TUBES.len() - 1);
        let tube = if k == 0 { 0 } else { tube };
        let force = 0.5 + 0.5 * v.studio.uniform(HOW);
        v.bank.strike(2 * tube, force);
        v.bank.strike(2 * tube + 1, force);
        let gap = 0.1 + 0.15 * v.studio.uniform(WHEN);
        next(&mut v.studio, force, gap);
    }
    let (tubes, _) = v.bank.tick(0.0);
    let st = &mut v.studio;
    let wood = st.band[1].bp(st.noise(KNOCK)) * st.s[3] * (-(t - st.s[2]) / 0.002).exp();
    tubes * 0.25 + wood * 0.05 + touch(st, t, 0.001) * 1.2
}

/// Bells rubbed rather than struck: pink noise, swelling over most of a
/// second and then easing off, drives twelve bell partials from 2.8 kHz up
/// at once, so the bells sing in instead of ringing out of a strike — the
/// rub catching and slipping in grains of a few tens of milliseconds.
fn bowed_bells(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PARTIALS: [(f64, f64); 12] = [
        (2_807.0, 1.6),
        (3_410.0, 1.3),
        (4_120.0, 0.9),
        (5_050.0, 0.7),
        (5_630.0, 0.8),
        (6_710.0, 0.8),
        (7_480.0, 0.75),
        (8_350.0, 0.7),
        (9_120.0, 0.45),
        (10_240.0, 0.35),
        (11_900.0, 0.25),
        (13_300.0, 0.15),
    ];
    const GRAINS: usize = 64;
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in PARTIALS.iter().enumerate() {
            v.bank.set(k, hz, 1.1 - 0.06 * k as f64, 1.0, gain, 0.0, fs);
        }
        v.studio.band[0].set(2_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    while due(st, t, GRAINS).is_some() {
        let u = st.uniform(HOW);
        let gap = 0.04 + 0.06 * st.uniform(WHEN);
        next(st, u * u * u * u * 20.0, gap);
    }
    let catch = 0.08 + st.s[3] * (-(t - st.s[2]) / 0.006).exp();
    let swell = rise(t, 0.75) * if t < 0.75 { 1.0 } else { fall(t - 0.75, 0.9) };
    let rub = st.pink(BOW);
    let bow = st.band[0].hp(rub) * swell * catch;
    v.bank.tick(bow).0 * 0.008
}

/// A slow glissando on a long bar tree: eighteen rods from 11.5 to 17.5 kHz,
/// dragged up and back down, each rod's tick heard, the strikes growing
/// heavier toward the top of the second pass and the rods left to ring.
fn glissando(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const RODS: usize = 18;
    const PASS: usize = 2 * RODS;
    if v.studio.n == 0 {
        for k in 0..RODS {
            let hz = 11_500.0 * (17_500.0f64 / 11_500.0).powf(k as f64 / (RODS - 1) as f64);
            v.bank.set(2 * k, hz, 1.6, 1.0, 1.0, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0023, 1.5, 1.0, 0.5, 0.0, fs);
        }
        v.studio.band[0].set(9_000.0, 0.707, fs);
    }
    while let Some(k) = due(&v.studio, t, PASS) {
        // Up the tree, then back down.
        let rod = if k < RODS { k } else { PASS - 1 - k };
        let swell = (std::f64::consts::PI * (k as f64 + 0.5) / PASS as f64 * 0.8).sin();
        let force = (0.15 + 0.85 * swell) * (0.5 + 0.5 * v.studio.uniform(HOW));
        v.bank.strike(2 * rod, force);
        v.bank.strike(2 * rod + 1, force);
        let gap = 0.045 * (0.75 + 0.5 * v.studio.uniform(WHEN));
        next(&mut v.studio, force, gap);
    }
    let (rods, _) = v.bank.tick(0.0);
    rods * 0.12 + touch(&mut v.studio, t, 0.0015) * 2.0
}

/// A bell tree: six nested bells, each with five inharmonic bell partials,
/// walked up from the largest with a beater, every strike a little
/// harder than the last, so the tree swells for a second and a half and
/// then rings away.
fn bell_tree(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BELLS: [f64; 6] = [6_740.0, 7_000.0, 7_250.0, 7_500.0, 7_800.0, 8_100.0];
    const RATIOS: [(f64, f64); 5] = [(1.0, 1.0), (1.37, 0.8), (1.62, 0.7), (2.02, 0.5), (2.41, 0.4)];
    const AT: [f64; 6] = [0.0, 0.32, 0.6, 0.86, 1.1, 1.35];
    if v.studio.n == 0 {
        for (b, &hz) in BELLS.iter().enumerate() {
            for (p, &(ratio, gain)) in RATIOS.iter().enumerate() {
                // A partial past the top of the recording is no partial.
                let f = hz * ratio;
                let gain = if f < fs * 0.45 { gain } else { 0.0 };
                v.bank.set(b * RATIOS.len() + p, f, 1.8 - 0.2 * p as f64, 1.0, gain, 0.0, fs);
            }
        }
        v.studio.band[0].set(4_000.0, 0.707, fs);
    }
    while let Some(b) = due(&v.studio, t, BELLS.len()) {
        let force = 0.1 + 0.9 * (b as f64 / (BELLS.len() - 1) as f64).powi(2);
        for p in 0..RATIOS.len() {
            v.bank.strike(b * RATIOS.len() + p, force);
        }
        let gap = AT.get(b + 1).map_or(1.0, |&at| at - AT[b]) * (0.92 + 0.16 * v.studio.uniform(WHEN));
        next(&mut v.studio, force, gap);
    }
    let (bells, _) = v.bank.tick(0.0);
    bells * 0.3 + touch(&mut v.studio, t, 0.0012) * 1.6
}
