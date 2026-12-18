//! Paper Room's found sounds: keys, glass and coins — small metal and glass
//! things shaken, slid and dropped, from a short jingle to a ring of keys
//! shaken twice.
//!
//! What moves is grains — a key, a coin, a shard landing — and what is heard
//! is what each grain rings: a bank of a few high modes, a band, or a comb.
//! A grain is one sample, so it strikes a bank with a drive of one at any
//! sample rate.

use super::super::super::*;
use super::super::shapes::{fall, rise};
use super::stage::{after, Sound};

#[rustfmt::skip]
pub(super) const PERC: [Sound; 4] = [
    Sound { name: "jingle", play: jingle, drive: 0.77, length: 0.344 },
    Sound { name: "slosh", play: slosh, drive: 0.49, length: 0.461 },
    Sound { name: "coins", play: coins, drive: 0.87, length: 0.533 },
    Sound { name: "key-ring", play: key_ring, drive: 2.08, length: 0.734 },
];

const GRAIN: u64 = 271;
const CLINK: u64 = 272;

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
