//! The shorter half of the percussion run, from the key after the toms: a
//! tick of a clave at the bottom, up through woodblocks, small drums,
//! metal tinks and a tabla stroke, to a stick crack in a room.
//!
//! The percussion folder of the era held a little of everything, so each of
//! these is a different instrument, and each instrument is a different
//! answer to what rings: one pinged resonance, a bar's modes, a skin's
//! Bessel modes, a sine feeding back on its own phase, a comb tuned to a
//! drum, a cloud of grains. The longer half is in `percussion_more`.

use super::super::super::*;
use super::super::acoustic::{BESSEL_ZERO, RETUNE_INTERVAL};
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim, unit_area, warm};
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 15] = [
    Sound { name: "tick", play: tick, drive: 0.37, length: 0.023 },
    Sound { name: "knuckle", play: knuckle, drive: 0.91, length: 0.041 },
    Sound { name: "tink", play: tink, drive: 0.44, length: 0.05 },
    Sound { name: "pop", play: pop, drive: 0.67, length: 0.041 },
    Sound { name: "bongo", play: bongo, drive: 0.54, length: 0.086 },
    Sound { name: "woodblock", play: woodblock, drive: 0.26, length: 0.077 },
    Sound { name: "agogo", play: agogo, drive: 0.67, length: 0.119 },
    Sound { name: "log", play: log, drive: 0.78, length: 0.143 },
    Sound { name: "scrape", play: scrape, drive: 0.98, length: 0.133 },
    Sound { name: "jingle-thump", play: jingle_thump, drive: 0.84, length: 0.14 },
    Sound { name: "dayan", play: dayan, drive: 1.22, length: 0.121 },
    Sound { name: "ting", play: ting, drive: 0.3, length: 0.23 },
    Sound { name: "comb-drum", play: comb_drum, drive: 0.54, length: 0.165 },
    Sound { name: "kalimba", play: kalimba, drive: 0.67, length: 0.14 },
    Sound { name: "crack-room", play: crack_room, drive: 0.78, length: 0.113 },
];

// Noise tags: no two layers of one sound read the same noise.
const STRIKE: u64 = 61;
const GRAIN: u64 = 62;
const WHEN: u64 = 63;
const AIR: u64 = 64;

/// The stick crack's room: small and hard, a few strong walls and a short
/// darkish tail that carries the crack on after it.
const HARD_ROOM: Space = Space {
    taps: [(3.0, 0.6), (7.0, 0.45), (12.0, 0.35), (19.0, 0.25), (27.0, 0.18)],
    predelay: 0.0,
    rt60: 0.45,
    damp: 6_000.0,
    size: 0.8,
    early: 0.3,
    tail: 0.6,
};

/// One resonance pinged by a click: a two-pole at 1.85 kHz with a Q of
/// fifty, which sings for twenty milliseconds and no longer — the shortest,
/// hardest tick of a clave, all tone and no body.
fn tick(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_850.0, 50.0, fs);
        st.band[1].set(900.0, 0.707, fs);
    }
    let click = st.noise(STRIKE) * (-t / 0.0004).exp();
    let ring = st.band[0].bp(click * 12.0) + click * 4.0;
    st.band[1].hp(ring) * fall(t, 0.05) * trim(t, 0.03, 0.008)
}

/// A knuckle on a box: pink noise through a wide resonance at 1.4 kHz and
/// a lower one, and the skin of the knuckle's brush above them, swelling in
/// over seventeen milliseconds the way a soft hand lands rather than a
/// stick, and gone twenty later.
fn knuckle(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_400.0, 1.4, fs);
        st.band[1].set(420.0, 2.0, fs);
        st.band[2].set(4_500.0, 0.707, fs);
    }
    let swell = if t < 0.017 { (t / 0.017).powi(2) } else { fall(t - 0.017, 0.02) };
    let n = st.pink(AIR) * swell;
    let wood = st.band[0].bp(n) + 0.5 * st.band[1].bp(n);
    let brush = st.band[2].hp(st.noise(STRIKE) * swell);
    wood * 3.0 + brush * 0.2
}

/// A small metal tink: five stiff, inharmonic modes from 4.9 kHz, the upper
/// ones carrying most of it, struck by a sharp tap whose own click rides on
/// top — a finger cymbal hit on its edge.
fn tink(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 5] = [
        (4_940.0, 0.03, 0.6),
        (7_130.0, 0.025, 1.0),
        (9_620.0, 0.02, 0.9),
        (11_880.0, 0.018, 1.2),
        (14_300.0, 0.015, 1.2),
    ];
    const TAP: f64 = 0.0001;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TAP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(8_000.0, 0.707, fs);
    }
    let (metal, _) = v.bank.tick(pulse(t, TAP));
    let st = &mut v.studio;
    let click = st.band[0].hp(st.noise(STRIKE)) * (-t / 0.001).exp();
    let shimmer = st.band[0].hp(st.noise(AIR)) * fall(t, 0.04);
    (metal * 1.5 + click * 2.5 + shimmer * 0.4) * trim(t, 0.045, 0.015)
}

/// A plastic pop: a two-pole ringing at 1.08 kHz for its body, a hollow
/// knock at 600 Hz under it, and the rattle of the shell above, noise
/// band-passed at 3 kHz and outlasting the ring.
fn pop(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_080.0, 40.0, fs);
        st.band[1].set(3_500.0, 0.8, fs);
        st.band[2].set(600.0, 5.0, fs);
        st.band[3].set(7_000.0, 0.707, fs);
    }
    let hit = st.noise(STRIKE) * (-t / 0.0008).exp();
    let body = st.band[0].bp(hit * 10.0) * fall(t, 0.1);
    let knock = st.band[2].bp(hit * 3.0);
    let shell = st.band[1].bp(st.noise(AIR)) * fall(t, 0.07) * rise(t, 0.001);
    st.band[3].lp(body + knock + shell * 0.5)
}

/// A bongo: the four lowest Bessel modes of a small, tight head from 181 Hz,
/// bent a little sharp by the slap and settling, struck by a short palm
/// whose slap is heard above it.
fn bongo(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BASE: f64 = 181.0;
    const PALM: f64 = 0.0012;
    if v.studio.n == 0 {
        for (k, zero) in BESSEL_ZERO.iter().take(4).enumerate() {
            let ratio = zero / BESSEL_ZERO[0];
            v.bank.set(k, BASE * ratio, 0.04 / (1.0 + k as f64), unit_area(PALM, fs), 1.0 / (1.0 + k as f64), 0.0, fs);
        }
        v.studio.band[0].set(3_000.0, 0.707, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(1.0 + 0.05 * (-t / 0.01).exp(), 4);
    }
    let palm = pulse(t, PALM);
    let (skin, _) = v.bank.tick(palm);
    let st = &mut v.studio;
    let slap = st.band[0].lp(st.noise(STRIKE) * (-t / 0.002).exp());
    skin * 2.5 + slap * 0.12
}

/// A woodblock: a bar's three lowest modes, 745 Hz and the 2.76 and 5.4
/// times above it a free bar gives, the upper ones dying first, rung by a
/// hard stick whose knock of noise sits around 2.5 kHz, over the hollow of
/// the block's slot, noise around the bar's own pitch.
fn woodblock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const STICK: f64 = 0.0004;
    if v.studio.n == 0 {
        v.bank.set(0, 745.0, 0.04, unit_area(STICK, fs), 1.0, 0.0, fs);
        v.bank.set(1, 745.0 * 2.76, 0.03, unit_area(STICK, fs), 0.9, 0.0, fs);
        v.bank.set(2, 745.0 * 5.4, 0.012, unit_area(STICK, fs), 0.5, 0.0, fs);
        v.studio.band[0].set(2_500.0, 1.2, fs);
        v.studio.band[1].set(760.0, 1.5, fs);
    }
    let (bar, _) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let knock = st.band[0].bp(st.noise(STRIKE)) * (-t / 0.002).exp();
    let pink = st.pink(AIR);
    let hollow = st.band[1].bp(pink) * fall(t, 0.06);
    bar * 2.0 + knock * 0.4 + hollow * 0.4
}

/// Two-operator FM, a 1.49 kHz carrier and a 630 Hz modulator whose index
/// falls: the upper sideband at 2.1 kHz is the bright strike, and what is
/// left is the pure 1.5 kHz ring — an agogo's tongue, struck and left.
fn agogo(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(1_800.0, 1.0, fs);
    }
    let index = 0.15 + 1.8 * (-t / 0.025).exp();
    let modulator = st.sine(1, 630.0, fs) * index;
    let p = st.ramp(0, 1_491.0, fs);
    let y = (std::f64::consts::TAU * p + modulator).sin();
    let strike = st.band[0].hp(st.noise(STRIKE)) * (-t / 0.004).exp();
    let pink = st.pink(AIR);
    let rattle = st.band[1].bp(pink) * fall(t, 0.06);
    y * rise(t, 0.0005) * fall(t, 0.15) * (0.5 + 0.5 * (-t / 0.03).exp()) + strike * 1.0 + rattle * 0.5
}

/// A slit log: a sine whose pitch rises from 365 to 411 Hz as the tongue
/// springs back, its third partial a quick knock above it, struck with a
/// soft mallet.
fn log(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    let f = 411.0 - 46.0 * (-t / 0.03).exp();
    let body = st.sine(0, f, fs) * fall(t, 0.14);
    let knock = st.sine(1, f * 3.1, fs) * fall(t, 0.03);
    (body + knock * 0.35) * rise(t, 0.0015)
}

/// A scrape: a dozen micro-strikes at random gaps over the first twenty
/// milliseconds, each a grain of noise, through two bands at 1.8 and
/// 3.6 kHz — a stick drawn across ridges rather than struck once.
fn scrape(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_820.0, 3.0, fs);
        st.band[1].set(3_600.0, 2.0, fs);
        st.band[2].set(9_000.0, 0.707, fs);
        // s[0]: when the next grain lands; s[1]: the grain's level.
        st.s[0] = 0.0;
        st.s[1] = 0.0;
    }
    if t >= st.s[0] && t < 0.025 {
        st.s[1] = 0.6 + 0.4 * st.uniform(WHEN);
        st.s[0] = t + 0.0012 + 0.0025 * st.uniform(GRAIN);
    }
    st.s[1] *= (-1.0 / (0.0007 * fs)).exp();
    let n = st.noise(STRIKE) * (st.s[1] + 0.25 * fall(t, 0.15) * rise(t, 0.015));
    let ridges = st.band[0].bp(n) + 0.8 * st.band[1].bp(n);
    st.band[2].lp(ridges) * 2.0
}

/// A thump and its jingles: a low 343 Hz sine knocked once, and above it
/// noise ring-modulated by two sines and band-passed at 3.5 kHz, which
/// rings on after the thump — so the sound gets brighter as it goes, a
/// frame drum's zils.
fn jingle_thump(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_500.0, 1.0, fs);
        st.band[1].set(1_500.0, 0.707, fs);
    }
    let thump = st.sine(0, 343.0 - 60.0 * (-t / 0.004).exp(), fs) * rise(t, 0.0008) * fall(t, 0.05);
    let zils = st.sine(1, 1_910.0, fs) * st.sine(2, 4_130.0, fs);
    let n = st.noise(GRAIN) * (0.5 + zils) * rise(t, 0.006) * fall(t, 0.15);
    let ring = st.band[0].bp(n);
    let jingles = st.band[1].hp(ring);
    thump * 0.9 + jingles * 1.2
}

/// A dayan, the tabla's treble drum, pressed rather than struck: its loaded
/// head rings in harmonics, made here by one sine at 820 Hz feeding back on
/// its own phase — the harder the finger presses, the more of the series it
/// sounds, easing to a near-pure tone as the finger lifts and the pitch
/// settles a little — under the brush of skin noise, all of it pressed in
/// over twenty milliseconds.
fn dayan(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(700.0, 0.9, fs);
    }
    let f = 820.0 * (1.0 + 0.04 * (-t / 0.02).exp());
    let index = 0.5 + 0.9 * (-t / 0.03).exp();
    let p = st.ramp(0, f, fs);
    // s[0]: the last sample, which bends this one's phase.
    let y = (std::f64::consts::TAU * p + index * st.s[0]).sin();
    st.s[0] = y;
    let pink = st.pink(AIR);
    let skin = st.band[0].bp(pink) * fall(t, 0.08);
    (y * fall(t, 0.13) + skin * 1.5) * rise(t, 0.02).powi(2)
}

/// A small bright metal: a 7.5 kHz sine whose level is wobbled at 1.17 kHz,
/// which splits it into a ring with two sidebands, an overtone at 11 kHz
/// that dies first, and a hard burst of noise above 9 kHz for the strike —
/// a ting.
fn ting(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(9_000.0, 0.707, fs);
    }
    let ring = st.sine(0, 7_520.0, fs) * (0.6 + 0.4 * st.sine(1, 1_170.0, fs));
    let overtone = st.sine(2, 10_960.0, fs) * fall(t, 0.16);
    let strike = st.band[0].hp(st.noise(STRIKE)) * fall(t, 0.06);
    ((ring * fall(t, 0.3) + overtone * 1.1) * 0.6 + strike * 1.2) * rise(t, 0.0003)
}

/// A drum as a comb: a dark thump fed into a delay line one period of
/// 248 Hz long, its feedback through a low-pass — which drags the pitch down
/// to about 220 — so the skin's pitch is the loop and its brightness dies
/// around it: a deep conga, plucked as a string is plucked.
fn comb_drum(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HZ: f64 = 248.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(500.0, 0.6, fs);
        st.band[1].set(80.0, 0.707, fs);
        st.band[2].set(250.0, 0.5, fs);
        st.s[0] = 0.0;
    }
    let pink = st.pink(STRIKE);
    let strike = st.band[2].lp(pink * (-t / 0.004).exp());
    let back = st.s[0];
    let x = strike + 0.96 * st.band[0].lp(back);
    st.s[0] = st.delay(x, fs / HZ);
    st.band[1].hp(x) * 60.0
}

/// A kalimba tine: a sine at 800 Hz that rings, and the tine's 5.4th
/// partial, a clank that is over in twenty-five milliseconds, with the
/// thumb's tick on top and the buzz of the tine against its bridge, noise
/// around 2 kHz.
fn kalimba(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(2_000.0, 1.5, fs);
    }
    let tine = st.sine(0, 800.0, fs) * fall(t, 0.18);
    let clank = st.sine(1, 800.0 * 5.4, fs) * fall(t, 0.025);
    let thumb = st.band[0].hp(st.noise(STRIKE)) * (-t / 0.0006).exp();
    let buzz = st.band[1].bp(st.noise(AIR)) * fall(t, 0.05);
    (tine * 0.5 + clank * 1.0 + thumb * 6.0 + buzz * 0.3) * rise(t, 0.0003)
}

/// A stick cracked against a hard edge in a small room: a short burst at
/// 900 Hz with a little of 1.65 kHz, then only the room — so it is all
/// attack and a low tail.
fn crack_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.era.room.tune(&HARD_ROOM, fs);
        v.studio.band[0].set(900.0, 2.0, fs);
        v.studio.band[1].set(1_650.0, 3.0, fs);
    }
    let st = &mut v.studio;
    let n = st.noise(STRIKE) * (-t / 0.0015).exp();
    let crack = st.band[0].bp(n) * 1.5 + st.band[1].bp(n) * 0.6;
    let dry = warm(crack * 2.0, 1.5) * trim(t, 0.012, 0.008);
    dry + v.era.room.tick(dry) * 0.4
}
