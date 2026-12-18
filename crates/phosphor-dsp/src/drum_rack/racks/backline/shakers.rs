//! The shakers, eleven keys: a seed pod flicked once at the bottom, a shaker
//! rolled for half a second at the top.
//!
//! A shaker is not a burst of noise. It is a crowd of small things — seeds,
//! sand, beads, shot — each striking the shell on its own, a few hundred to
//! many thousand times a second, while the hand drives them one way and
//! back. So every recipe here is grains: single strikes landing at random,
//! as many and as hard as the hand's motion makes them, each ringing
//! whatever it struck. The shakers differ in what the grains are and what
//! they hit — a husk, a plastic egg, a steel bead chain, a gourd, a tube, a
//! basket, tambourine jingles — and in how the hand moves them.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{after, Studio};
use super::Sound;

/// The shakers that play the kit's hi-hat: the egg, among the nearest the
/// middle of all the references, closed; the tightest for the pedal; and
/// the one rolled for half a second open.
pub(super) const CLOSED: &str = "egg";
pub(super) const PEDAL: &str = "seed-pod";
pub(super) const OPEN: &str = "rolled";

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 11] = [
    Sound { name: "seed-pod", play: seed_pod, drive: 1.5, length: 0.072 },
    Sound { name: "egg", play: egg, drive: 0.5, length: 0.112 },
    Sound { name: "sand-tube", play: sand_tube, drive: 1.5, length: 0.133 },
    Sound { name: "cabasa", play: cabasa, drive: 1.5, length: 0.117 },
    Sound { name: "maraca", play: maraca, drive: 2.5, length: 0.113 },
    Sound { name: "long-tube", play: long_tube, drive: 1.5, length: 0.186 },
    Sound { name: "caxixi", play: caxixi, drive: 1.5, length: 0.27 },
    Sound { name: "two-way", play: two_way, drive: 1.5, length: 0.298 },
    Sound { name: "rattle", play: rattle, drive: 1.5, length: 0.167 },
    Sound { name: "jingles", play: jingles, drive: 0.15, length: 0.221 },
    Sound { name: "rolled", play: rolled, drive: 1.5, length: 0.453 },
];

const GRAIN: u64 = 81;
const SECOND: u64 = 82;
const HAND: u64 = 83;
const AIR: u64 = 84;

/// The hand's grains — see [`Studio::grain`] — the first of them landing as
/// the hand moves, so no shaker starts silent.
fn grain(st: &Studio, tag: u64, rate: f64, motion: f64, fs: f64) -> f64 {
    if st.n == 0 {
        motion
    } else {
        st.grain(tag, rate, motion, fs)
    }
}

/// A stroke of the hand: its motion rising from a quarter over `attack`
/// seconds, then falling 40 dB in `d`.
fn stroke(t: f64, attack: f64, d: f64) -> f64 {
    (0.25 + 0.75 * rise(t, attack)) * fall(t, d)
}

/// A dry seed pod flicked once: dense small seeds, six thousand strikes a
/// second, against a thin husk that rings a broad band at 8.4 kHz.
fn seed_pod(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(8_400.0, 1.5, fs);
        st.band[1].set(12_000.0, 0.707, fs);
        st.band[2].set(4_000.0, 0.707, fs);
    }
    let g = grain(st, GRAIN, 6_000.0, stroke(t, 0.015, 0.08), fs);
    (st.band[0].bp(g) * 1.6 + st.band[1].hp(g) * 0.5 + st.band[2].bp(g) * 0.4) * 3.0
}

/// A plastic egg: fewer, harder grains, each ringing the two resonances of
/// a hollow plastic shell at 7 and 8.3 kHz, the stroke held and then
/// stopped dead as the shot lands at the far end.
fn egg(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_000.0, 5.0, fs);
        st.band[1].set(8_300.0, 5.0, fs);
        st.band[2].set(3_000.0, 0.707, fs);
    }
    let motion = (0.25 + 0.75 * rise(t, 0.025)) * if t < 0.08 { 1.0 } else { fall(t - 0.08, 0.04) };
    let g = grain(st, GRAIN, 1_500.0, motion, fs);
    let shell = st.band[0].bp(g) + st.band[1].bp(g) * 0.8;
    st.band[2].hp(shell * 2.5 + g * 0.6)
}

/// Fine sand in a tube: twelve thousand tiny strikes a second, each too
/// small to ring anything, so only their hiss above 7 kHz is heard.
fn sand_tube(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_000.0, 0.707, fs);
        st.band[1].set(16_000.0, 0.707, fs);
    }
    let g = grain(st, GRAIN, 12_000.0, stroke(t, 0.02, 0.11), fs);
    let hiss = st.band[0].hp(g);
    st.band[1].lp(hiss) * 5.0
}

/// A cabasa: a chain of steel beads dragged over a ridged steel sleeve, so
/// each grain rings five short metal modes from 5.8 to 13 kHz, and the
/// ridges give the strikes a ratchet at 160 a second under the random ones.
fn cabasa(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BEAD: [(f64, f64); 5] = [(5_760.0, 2.0), (7_180.0, 0.6), (9_060.0, 0.9), (10_490.0, 0.8), (12_930.0, 0.6)];
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in BEAD.iter().enumerate() {
            v.bank.set(k, hz, 0.006, 1.0, gain, 0.0, fs);
        }
        v.studio.band[0].set(3_000.0, 0.707, fs);
        v.studio.band[1].set(10_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let ridge = 0.6 + 0.4 * (std::f64::consts::TAU * st.ramp(0, 160.0, fs)).sin();
    let g = grain(st, GRAIN, 2_000.0 * ridge, stroke(t, 0.03, 0.13), fs);
    let (beads, _) = v.bank.tick(g);
    let st = &mut v.studio;
    let rasp = st.band[1].hp(g) * 1.5;
    (st.band[0].hp(beads * 0.3 + g * 0.5) + rasp) * 2.5
}

/// A maraca: big hard seeds, nine hundred strikes a second, inside a gourd
/// whose cavity rings at 3.3 kHz and sinks to 2.7 as the seeds pile to one
/// end, with each seed's own click above — the most like wood.
fn maraca(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.707, fs);
        st.band[1].set(10_000.0, 0.707, fs);
    }
    let g = grain(st, GRAIN, 900.0, stroke(t, 0.025, 0.14), fs);
    let cavity = 2_700.0 + 600.0 * (-t / 0.05).exp();
    let gourd = st.sweep[0].bandpass(g, cavity, 4.0, fs);
    let hard = st.band[0].hp(g);
    let seed = st.band[1].lp(hard);
    (gourd * 2.5 + seed * 5.0) * 3.0
}

/// A long tube: grains falling the length of a closed tube, rising in over
/// 35 ms as the shot gets moving, each strike answered by the tube's own
/// comb a millisecond later; only the top of it is left.
fn long_tube(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(9_000.0, 0.707, fs);
        st.band[1].set(13_000.0, 1.0, fs);
    }
    let g = grain(st, GRAIN, 5_000.0, stroke(t, 0.035, 0.18), fs);
    let tube = st.delay(g + st.s[0] * 0.6, 0.0011 * fs);
    st.s[0] = tube;
    let x = st.band[0].hp(g + tube);
    (x + st.band[1].bp(x) * 0.8) * 3.0
}

/// A caxixi: seeds in a woven basket with a gourd for a base. The seeds
/// swish through the weave, pink and mid-bright, and 50 ms in they land on
/// the hard base all at once — a soft thump at 95 Hz and a knock of the
/// gourd at 600 Hz and 3.1 kHz.
fn caxixi(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const LAND: f64 = 0.05;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_600.0, 1.2, fs);
        st.band[1].set(3_100.0, 2.0, fs);
        st.band[2].set(2_000.0, 0.707, fs);
        st.band[3].set(9_000.0, 0.707, fs);
        st.band[4].set(600.0, 1.0, fs);
    }
    let motion = stroke(t, 0.05, 0.25);
    let g = grain(st, GRAIN, 1_800.0, motion, fs);
    let air = st.pink(AIR);
    let weave = st.band[0].bp(g) * 1.5 + st.band[3].hp(g) * 0.05 + st.band[2].hp(air) * motion * 0.1;
    let landing = grain(st, SECOND, 4_000.0, after(t, LAND, 0.03), fs);
    let base = st.band[1].bp(landing) * 2.0 + st.band[4].bp(landing) * 4.0;
    let thump = st.sine(0, 95.0, fs) * after(t, LAND, 0.2) * rise((t - LAND).max(0.0), 0.003) * 0.02;
    (weave + base + thump) * 4.0
}

/// Forward and back: two strokes 60 ms apart, the second softer and longer,
/// the shot hitting the shell's end at each, which knocks the shell itself
/// at 180 Hz; between, only the hiss of grains above 6 kHz.
fn two_way(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BACK: f64 = 0.06;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_000.0, 0.707, fs);
        st.band[1].set(180.0, 6.0, fs);
        st.band[2].set(7_500.0, 2.0, fs);
        st.band[3].set(16_000.0, 0.707, fs);
    }
    let motion = if t < BACK { stroke(t, 0.02, 0.08) } else { stroke(t - BACK, 0.01, 0.45) * 0.3 };
    let g = grain(st, GRAIN, 2_200.0, motion, fs);
    let ends = st.noise(HAND) * (after(t, 0.03, 0.012) + 0.8 * after(t, BACK + 0.03, 0.012));
    let shell = st.band[1].bp(ends) * 0.6;
    let grains = st.band[0].hp(g) + st.band[2].bp(g) * 0.8;
    (st.band[3].lp(grains) + shell) * 4.0
}

/// A rattle shaken fast: six bursts of shot 28 ms apart, swelling for the
/// first four and dying after, the early strikes on a lower 4.5 kHz shell
/// and the later ones up at 8 kHz as the hand closes round it.
fn rattle(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const EVERY: f64 = 0.028;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_500.0, 3.0, fs);
        st.band[1].set(8_100.0, 2.0, fs);
        st.band[2].set(5_000.0, 0.707, fs);
    }
    let shake = (t / EVERY + 0.5).fract();
    let burst = (-shake * EVERY / 0.006).exp() * if t < 6.0 * EVERY { 1.0 } else { 0.0 };
    let swell = (0.1 + 0.9 * rise(t, 0.12)) * fall(t, 0.3);
    let g = grain(st, GRAIN, 6_000.0, burst * swell + 0.05 * swell, fs);
    let late = (t / 0.17).min(1.0);
    let shell = st.band[0].bp(g) * (1.0 - late) * 0.5 + st.band[1].bp(g) * late;
    st.band[2].hp(shell) * 18.0
}

/// Tambourine jingles: pairs of thin metal discs, seven modes from 6 to
/// 15 kHz ringing about a tenth of a second, struck all at once by the
/// hand's first jolt and then by the jingles chattering against each other.
fn jingles(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const DISC: [(f64, f64, f64); 7] = [
        (6_130.0, 0.06, 0.9),
        (7_410.0, 0.07, 1.0),
        (8_870.0, 0.08, 1.0),
        (9_640.0, 0.09, 0.9),
        (11_890.0, 0.12, 1.3),
        (13_350.0, 0.09, 1.0),
        (14_920.0, 0.07, 0.8),
    ];
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in DISC.iter().enumerate() {
            v.bank.set(k, hz, ring, 1.0, gain, 0.0, fs);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let chatter = grain(st, GRAIN, 500.0, fall(t, 0.25), fs);
    let (discs, _) = v.bank.tick(chatter);
    let st = &mut v.studio;
    st.band[0].hp(discs * 0.4 + chatter * 1.2) * 3.0
}

/// A shaker rolled in the hand: the stroke swaying nine times a second for
/// half a second, fading, the grains through a 7.5 kHz band with the hand's
/// own low rub under them.
fn rolled(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_500.0, 1.5, fs);
        st.band[1].set(11_000.0, 0.707, fs);
        st.band[2].set(50.0, 0.707, fs);
    }
    let roll = 0.8 + 0.2 * (std::f64::consts::TAU * st.ramp(0, 9.0, fs)).cos();
    let g = grain(st, GRAIN, 3_500.0, roll * stroke(t, 0.015, 0.45), fs);
    let hand = st.pink(HAND);
    let rub = st.band[2].lp(hand) * fall(t, 0.3) * 0.08;
    (st.band[0].bp(g) * 1.4 + st.band[1].hp(g) * 0.8 + rub) * 2.0
}
