//! The found sounds, shortest first: a pair of sticks, a knock with a low
//! thump that blooms after it, keys shaken once, a soft swipe across cloth,
//! glass sliding about, coins dropped on a table, and a ring of keys shaken
//! twice.
//!
//! What moves in the keys, the glass and the coins is grains — a key, a
//! coin, a shard landing — and what is heard is what each grain rings: a
//! bank of a few high modes, a band, or a comb. A grain is one sample, so it
//! strikes a bank with a drive of one at any sample rate.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{after, pulse, unit_area, Sound};

#[rustfmt::skip]
pub(super) const PERC: [Sound; 7] = [
    Sound { name: "sticks", play: sticks, drive: 0.71, length: 0.168 },
    Sound { name: "knock-thump", play: knock_thump, drive: 0.38, length: 0.276 },
    Sound { name: "jingle", play: jingle, drive: 0.77, length: 0.344 },
    Sound { name: "swipe", play: swipe, drive: 1.5, length: 0.405 },
    Sound { name: "slosh", play: slosh, drive: 0.49, length: 0.461 },
    Sound { name: "coins", play: coins, drive: 0.87, length: 0.533 },
    Sound { name: "key-ring", play: key_ring, drive: 2.08, length: 0.734 },
];

// Each layer's own noise, by tag. A tag's number is what its noise is, so
// these numbers stay as they are whatever the names.
const CLOTH: u64 = 131;
const GRIP: u64 = 132;
const TAP: u64 = 133;
const STICK: u64 = 231;
const GRAIN: u64 = 271;
const CLINK: u64 = 272;

/// Two sticks struck together: three short wooden modes from 2.5 to
/// 4.3 kHz and one of the stick's length at 640 Hz, the snap of the
/// contact, and the sticks bouncing once against each other 30 ms later,
/// softer.
fn sticks(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 4] =
        [(640.0, 0.03, 0.3), (2_530.0, 0.09, 0.8), (3_310.0, 0.1, 1.0), (4_330.0, 0.07, 0.7)];
    const TIP: f64 = 0.0003;
    const BOUNCE: f64 = 0.03;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(3_000.0, 0.8, fs);
    }
    let strike = pulse(t, TIP) + if t >= BOUNCE { 0.25 * pulse(t - BOUNCE, TIP) } else { 0.0 };
    let (wood, _) = v.bank.tick(strike);
    let st = &mut v.studio;
    let snap = st.band[0].bp(st.noise(STICK)) * (-t / 0.0008).exp();
    wood * 0.5 + snap * 3.0
}

/// A knock on something small and hollow — a crack from 500 Hz to 7 kHz
/// that is over in 20 ms, with a 265 Hz mode ringing in it — and a low
/// thump at 45 and 78 Hz that blooms 100 ms after it and hangs on, the way a desk or
/// a case answers a knock.
fn knock_thump(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const KNOCK: [(f64, f64, f64); 2] = [(265.0, 0.03, 1.0), (790.0, 0.015, 0.5)];
    const TIP: f64 = 0.0005;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in KNOCK.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(7_000.0, 0.707, fs);
        v.studio.band[1].set(500.0, 0.707, fs);
    }
    let (knock, _) = v.bank.tick(pulse(t, TIP));
    let st = &mut v.studio;
    let n = st.noise(TAP) * (0.7 * (-t / 0.004).exp() + 0.3 * (-t / 0.02).exp());
    let high = st.band[1].hp(n);
    let crack = st.band[0].lp(high);
    let bloom = rise(t, 0.1) * if t < 0.1 { 1.0 } else { after(t, 0.1, 0.5) };
    let thump = st.sine(0, 45.0, fs) * bloom + st.sine(1, 78.0, fs) * bloom * 0.35;
    crack * 3.0 + knock * 0.6 + thump * 0.1
}

/// Keys shaken once: a few dozen small strikes over half a second, each
/// one ringing six inharmonic modes of a key from 3 to 13 kHz.
fn jingle(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [f64; 6] = [3_120.0, 4_930.0, 6_870.0, 8_640.0, 10_810.0, 12_740.0];
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.05 + 0.01 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(2_000.0, 0.707, fs);
    }
    let motion = rise(t, 0.004) * (0.5 * (-t / 0.03).exp() + 0.5 * fall(t, 1.0));
    let strike = v.studio.grain(GRAIN, 80.0, motion, fs);
    let (keys, _) = v.bank.tick(strike);
    let st = &mut v.studio;
    let tick = st.band[0].hp(strike);
    keys * 0.25 + tick * 0.3
}

/// A hand brushed across cloth: a touch of brighter friction where it
/// starts, then pink noise in the low mids that swells for 140 ms and falls
/// away, roughened by the hand's own unevenness.
fn swipe(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(300.0, 1.6, fs);
        st.band[1].set(700.0, 1.2, fs);
        st.band[2].set(1_100.0, 1.0, fs);
        st.band[3].set(1_200.0, 1.2, fs);
        st.band[4].set(40.0, 0.707, fs);
        st.band[5].set(1_800.0, 0.707, fs);
    }
    let cloth = st.pink(CLOTH);
    let rough = st.band[4].lp(st.noise(GRIP) * 6.0).clamp(-1.0, 1.0);
    let grip = 0.15 + 0.85 * rough * rough;
    let swell = rise(t, 0.14) * if t < 0.14 { 1.0 } else { fall(t - 0.14, 0.26) };
    let body = st.band[0].bp(cloth) * 0.3 + st.band[1].bp(cloth) + st.band[2].bp(cloth) * 0.8;
    let friction = st.band[3].bp(st.noise(CLOTH ^ 1));
    let touch = st.band[5].lp(friction) * (0.7 * (-t / 0.006).exp() + 0.3 * fall(t, 0.3));
    body * swell * grip * 4.0 + touch * 0.9
}

/// Glass and metal sliding about in something: a knock as it is picked up,
/// then a slow swell of grains that peaks after a tenth of a second and dies
/// away, rung through bands at
/// 3.4 and 6 kHz with nothing to fix a pitch.
fn slosh(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_400.0, 2.0, fs);
        st.band[1].set(6_000.0, 1.6, fs);
        st.band[2].set(1_200.0, 0.707, fs);
    }
    let motion = 0.5 * (-t / 0.005).exp() + rise(t, 0.12) * if t < 0.12 { 1.0 } else { fall(t - 0.12, 0.42) };
    let g = st.grain(GRAIN, 2_500.0, motion, fs);
    let high = st.band[2].hp(g);
    st.band[0].bp(high) * 2.0 + st.band[1].bp(high) * 1.5
}

/// Coins dropped on a table: six clinks, each nearer the last as they
/// settle, each one a strike of six inharmonic disc modes from 3.4 to
/// 11.8 kHz ringing on after it.
fn coins(v: &mut DrumVoice, _t: f64, fs: f64) -> f64 {
    const MODES: [f64; 6] = [3_420.0, 5_610.0, 7_390.0, 8_520.0, 9_710.0, 11_830.0];
    const AT: [(f64, f64); 6] = [(0.0, 1.0), (0.09, 0.4), (0.16, 0.45), (0.21, 0.25), (0.245, 0.2), (0.27, 0.15)];
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.11 + 0.025 * k as f64, 1.0, 1.0 / (1.0 + 0.3 * k as f64), 0.0, fs);
        }
    }
    // Each clink lands on one sample, the one nearest its time.
    let n = v.studio.n;
    let strike: f64 = AT.iter().filter(|&&(at, _)| (at * fs).round() as u64 == n).map(|&(_, level)| level).sum();
    let (disc, _) = v.bank.tick(strike * v.studio.noise(CLINK).signum());
    disc * 0.3
}

/// A ring of keys shaken twice: two bursts of keys jangling, a quarter
/// second and half a second in, each grain ringing a short comb of a key's
/// length — a small jingle as they are picked up, the first shake swelling
/// in, the second the shorter.
fn key_ring(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 0.707, fs);
        st.band[1].set(11_000.0, 0.707, fs);
        // s[0]: the comb's last output.
    }
    let first = 0.6 * (-t / 0.01).exp() + rise(t, 0.2) * if t < 0.25 { 1.0 } else { after(t, 0.25, 0.25) };
    let second = after(t, 0.46, 0.3) * 1.4;
    let g = st.grain(GRAIN, 1_800.0, first + second, fs);
    let y = g + 0.45 * st.s[0];
    st.s[0] = st.delay(y, fs / 7_300.0);
    let high = st.band[0].hp(y);
    st.band[1].lp(high) * 0.8
}
