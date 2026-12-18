//! The closed hats, fourteen keys from A#5: the tightest at the bottom, a
//! hat closing slowly from half open at the top. Every one of them chokes a
//! ringing open hat — see the kit's notes on the hi-hat.
//!
//! What sets one closed hat apart from another is what the metal is: plain
//! filtered air, a plate's modes, an FM metal, a comb's ring, beads, plates
//! chattering against each other. Each recipe is one of those, not one noise
//! at several filters.

use super::super::super::*;
use super::super::acoustic::plate_ratio;
use super::super::shapes::{fall, rise};
use super::stage::{after, pulse, trim, unit_area};
use super::Sound;

#[rustfmt::skip]
pub(super) const HATS: [Sound; 14] = [
    Sound { name: "tight", play: tight, drive: 1.65, length: 0.064 },
    Sound { name: "stick-tick", play: stick_tick, drive: 1.6, length: 0.039 },
    Sound { name: "air", play: air, drive: 1.48, length: 0.067 },
    Sound { name: "digital", play: digital, drive: 1.5, length: 0.06 },
    Sound { name: "dark-fm", play: dark_fm, drive: 1.4, length: 0.083 },
    Sound { name: "two-plates", play: two_plates, drive: 1.3, length: 0.068 },
    Sound { name: "trashy-comb", play: trashy_comb, drive: 1.55, length: 0.12 },
    Sound { name: "bright-fm", play: bright_fm, drive: 1.3, length: 0.11 },
    Sound { name: "shimmer", play: shimmer, drive: 1.3, length: 0.11 },
    Sound { name: "lo-fi", play: lo_fi, drive: 2.7, length: 0.14 },
    Sound { name: "chatter", play: chatter, drive: 1.3, length: 0.15 },
    Sound { name: "ringing-plate", play: ringing_plate, drive: 0.48, length: 0.16 },
    Sound { name: "beads", play: beads, drive: 1.2, length: 0.18 },
    Sound { name: "closing", play: closing, drive: 1.1, length: 0.25 },
];

const METAL: u64 = 41;
const TICK: u64 = 42;
const WHEN: u64 = 43;
const SIZE: u64 = 44;
const CHICK: u64 = 45;
const SHIFT: u64 = 46;

/// Air through a resonance at 8 kHz, a little of it at 4 and the top rolled
/// off at 13: the plainest closed hat there is, and the shortest.
fn tight(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 1.2, fs);
        st.band[1].set(8_000.0, 1.0, fs);
        st.band[2].set(13_000.0, 0.707, fs);
    }
    let n = st.noise(METAL) * rise(t, 0.0003) * fall(t, 0.055);
    let metal = st.band[0].bp(n) * 0.5 + st.band[1].bp(n);
    st.band[2].lp(metal)
}

/// The stick's tip: a 0.2 ms tap through a 9 kHz band, ringing eight short
/// inharmonic modes of a tight pair of hats, over a moment of shimmer.
fn stick_tick(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [f64; 8] = [5_870.0, 6_930.0, 7_710.0, 8_640.0, 9_950.0, 10_870.0, 12_310.0, 13_400.0];
    const TAP: f64 = 0.0002;
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.02 + 0.002 * k as f64, unit_area(TAP, fs), 1.0 / (1.0 + k as f64 * 0.2), 0.0, fs);
        }
        v.studio.band[0].set(9_000.0, 1.5, fs);
        v.studio.band[1].set(3_000.0, 0.707, fs);
        v.studio.band[2].set(14_000.0, 0.707, fs);
    }
    let tap = pulse(t, TAP);
    let (ring, _) = v.bank.tick(tap);
    let st = &mut v.studio;
    let tip = st.band[0].bp(tap + st.noise(TICK) * (-t / 0.001).exp());
    let shimmer = st.band[1].hp(st.noise(METAL)) * fall(t, 0.025);
    st.band[2].lp(ring * 0.4 + tip * 0.3 + shimmer * 0.5)
}

/// Only the top: noise twice through a 7 kHz high-pass, with a lift at
/// 11 kHz and nothing past 16 — the air over a hat more than the hat.
fn air(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_000.0, 0.707, fs);
        st.band[1].set(7_000.0, 0.707, fs);
        st.band[2].set(11_000.0, 1.2, fs);
        st.band[3].set(16_000.0, 0.707, fs);
    }
    let n = st.noise(METAL) * rise(t, 0.0003) * fall(t, 0.06);
    let once = st.band[0].hp(n);
    let air = st.band[1].hp(once) + 0.7 * st.band[2].bp(n);
    st.band[3].lp(air)
}

/// A hat from a chip rather than a cymbal: a seven-bit shift register
/// clocked at 31 kHz, whose 127-step sequence repeats 244 times a second, so
/// its noise is a comb of lines — metallic where white noise is air —
/// through a band at 8 kHz, struck hard, held, and cut at 45 ms.
fn digital(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const CLOCK: f64 = 31_000.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(8_000.0, 0.9, fs);
        st.band[1].set(11_500.0, 1.4, fs);
        st.band[2].set(5_000.0, 0.707, fs);
        // s[0]: the register, never all zeros; s[1]: the clock's phase.
        st.s[0] = 1.0;
    }
    st.s[1] += CLOCK / fs;
    if st.s[1] >= 1.0 {
        st.s[1] -= 1.0;
        let r = st.s[0] as u32;
        let bit = ((r >> 6) ^ (r >> 5)) & 1;
        st.s[0] = f64::from(((r << 1) | bit) & 0x7f);
    }
    let x = if st.s[0] as u32 & 1 == 1 { 1.0 } else { -1.0 };
    let x = x * rise(t, 0.0003) * (0.45 + 0.55 * (-t / 0.002).exp()) * fall(t, 0.08) * trim(t, 0.045, 0.02);
    let high = st.band[2].hp(x);
    st.band[0].bp(high) + 0.15 * st.band[1].bp(high)
}

/// A dark FM metal: a 3.1 kHz carrier under a modulator at 1.47 times it,
/// the index falling as it closes, through a band at 3.6 kHz.
fn dark_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_600.0, 0.7, fs);
        st.band[1].set(2_000.0, 0.707, fs);
    }
    let index = 2.0 + 2.0 * (-t / 0.02).exp();
    let modulator = st.sine(1, 3_100.0 * 1.47, fs) * index;
    let p = st.ramp(0, 3_100.0, fs);
    let metal = (std::f64::consts::TAU * p + modulator).sin();
    let n = st.pink(METAL);
    let x = (metal * 0.6 + n * 1.2) * rise(t, 0.0004) * fall(t, 0.08);
    st.band[0].bp(x) + 0.3 * st.band[1].hp(x)
}

/// Two plates clamped together: sixteen modes of a hat struck by a short
/// burst and damped fast, as clamped plates are, under their wash, the top
/// rolled off at 12 kHz.
fn two_plates(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 16;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 3_300.0 * plate_ratio(k, 0.56, 1.0);
            v.bank.set(k, hz, 0.035 - 0.001 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(7_000.0, 0.707, fs);
        v.studio.band[1].set(12_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(METAL) * (-t / 0.0015).exp();
    let (plates, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let wash = st.band[0].hp(st.noise(TICK)) * fall(t, 0.07);
    st.band[1].lp(plates * 0.03 + wash * 0.6) * rise(t, 0.0003)
}

/// Noise through a feedback comb tuned to 2.7 kHz — a short metallic ring
/// with every harmonic of it — then a band at 6 kHz and a little low-mid
/// clank: a trashy, cheap-sounding hat, on purpose.
fn trashy_comb(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_000.0, 0.7, fs);
        st.band[1].set(800.0, 2.0, fs);
    }
    let n = st.noise(METAL) * rise(t, 0.0004) * fall(t, 0.11);
    let back = st.s[0];
    let ring = st.delay(n + 0.55 * back, fs / 2_700.0);
    st.s[0] = ring;
    st.band[0].bp(ring) + 0.6 * st.band[1].bp(ring)
}

/// Three FM pairs at inharmonic ratios high in the band, bright and fizzy,
/// from 5 to 14 kHz — and cut as the sample was.
fn bright_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PAIRS: [(f64, f64); 3] = [(4_100.0, 1.37), (6_300.0, 1.53), (8_200.0, 1.29)];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.707, fs);
        st.band[1].set(14_000.0, 0.707, fs);
    }
    let index = 4.0 * (0.6 + 0.4 * (-t / 0.03).exp());
    let mut metal = 0.0;
    for (k, &(carrier, ratio)) in PAIRS.iter().enumerate() {
        let m = st.sine(k + 3, carrier * ratio, fs) * index;
        let p = st.ramp(k, carrier, fs);
        metal += (std::f64::consts::TAU * p + m).sin();
    }
    let x = (metal / 3.0 + st.noise(TICK) * 0.4) * rise(t, 0.0003) * fall(t, 0.13);
    let high = st.band[0].hp(x);
    st.band[1].lp(high) * trim(t, 0.105, 0.012)
}

/// Air moved up the spectrum: noise below 3.5 kHz multiplied by a 12 kHz
/// sine, which lifts the whole band to sit around it, so the hat is all
/// shimmer above 8.5 kHz with nothing of a hat's body under it.
fn shimmer(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_500.0, 0.707, fs);
        st.band[1].set(8_500.0, 0.707, fs);
    }
    let low = st.band[0].lp(st.noise(SHIFT));
    let lifted = low * st.sine(0, 12_000.0, fs) * rise(t, 0.0004) * fall(t, 0.105);
    st.band[1].hp(lifted) * 2.0
}

/// A hat off an old sampler: the noise held for a sixth of a millisecond at
/// a time, so it folds and grains, band-passed at 2.5 kHz over a little low
/// knock at 70 and 160 Hz, and with the soft front of a slow converter.
fn lo_fi(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const HOLD: f64 = 1.0 / 6_000.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.5, fs);
        st.band[1].set(160.0, 2.0, fs);
        st.band[2].set(70.0, 2.0, fs);
    }
    // s[0]: time to the next held word; s[1]: the word.
    st.s[0] -= 1.0 / fs;
    if st.s[0] <= 0.0 {
        st.s[0] += HOLD;
        st.s[1] = st.noise(METAL);
    }
    let env = rise(t, 0.025) * fall(t, 0.12);
    let grain = st.band[0].bp(st.s[1] * env);
    let n = st.noise(TICK) * rise(t, 0.01) * fall(t, 0.06);
    let knock = st.band[1].bp(n) + st.band[2].bp(n);
    grain * 1.2 + knock * 2.5
}

/// Plates chattering: noise gated by short bursts at random 2-6 ms
/// intervals, each a different size, over 140 ms.
fn chatter(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.707, fs);
        st.band[1].set(7_500.0, 1.0, fs);
        st.band[2].set(13_000.0, 0.707, fs);
    }
    // s[0]: seconds to the next contact; s[1]: the contact's envelope.
    st.s[0] -= 1.0 / fs;
    if st.s[0] <= 0.0 {
        let when = st.uniform(WHEN);
        let size = st.uniform(SIZE);
        st.s[0] = 0.002 + 0.004 * when;
        st.s[1] = 0.5 + 0.5 * size;
    }
    st.s[1] *= (-1.0 / (0.0012 * fs)).exp();
    let gate = 0.35 + st.s[1];
    let n = st.pink(METAL) * gate * rise(t, 0.0004) * fall(t, 0.14);
    let metal = st.band[0].hp(n) + 0.5 * st.band[1].bp(n);
    st.band[2].lp(metal) * 2.5
}

/// One plate struck and let ring: twelve modes up to 14 kHz from a short
/// burst, under a little wash, so it rings as metal more than it hisses.
fn ringing_plate(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 12;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 6_000.0 * plate_ratio(k + 4, 0.45, 1.5) / plate_ratio(4, 0.45, 1.5);
            v.bank.set(k, hz, 0.09 - 0.003 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
        v.studio.band[1].set(3_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(TICK) * (-t / 0.002).exp();
    let (plate, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let wash = st.band[1].hp(st.noise(METAL)) * fall(t, 0.15);
    st.band[0].hp(plate) * 0.1 + wash * 0.5
}

/// Beads, not metal: collisions at random, more of them the harder it was
/// shaken, each a burst of noise through a 5.5 kHz resonance — the shaker
/// some producers played their hats on.
fn beads(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_500.0, 1.6, fs);
        st.band[1].set(7_000.0, 1.2, fs);
        st.s[0] = 1.0;
    }
    let dt = 1.0 / fs;
    // s[0]: shake energy; s[1]: the sound of the latest collisions.
    st.s[0] *= (-dt / 0.045).exp();
    let chance = st.uniform(WHEN);
    if chance < 500.0 * dt {
        st.s[1] += st.s[0] * (0.5 + 0.5 * st.uniform(SIZE));
    }
    st.s[1] *= (-dt / 0.0015).exp();
    let n = st.noise(METAL) * st.s[1] * trim(t, 0.17, 0.03);
    st.band[0].bp(n) + 0.25 * st.band[1].bp(n)
}

/// A hat struck half open and closed by the foot a quarter of a second
/// later: the sizzle, then the chick of the plates meeting, and silence.
fn closing(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const CLOSE: f64 = 0.235;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_500.0, 0.9, fs);
        st.band[1].set(7_000.0, 1.0, fs);
        st.band[2].set(2_500.0, 1.5, fs);
    }
    // The stroke's own decay, then the half-open plates' slower sizzle.
    let level = 0.85 * fall(t, 0.06) + 0.15 * fall(t, 0.5);
    let n = st.pink(METAL) * rise(t, 0.0005) * level * trim(t, CLOSE, 0.006);
    let sizzle = st.band[0].bp(n) + 0.6 * st.band[1].bp(n);
    let chick = st.band[2].bp(st.noise(CHICK)) * after(t, CLOSE, 0.04);
    sizzle * 2.5 + chick * 0.1
}
