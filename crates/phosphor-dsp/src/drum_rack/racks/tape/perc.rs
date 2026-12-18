//! Late Night Tape's two found sounds: a soft swipe, and a knock with a low
//! thump that blooms after it.

use super::super::super::*;
use super::stage::{after, pulse, unit_area, Sound};
use super::super::shapes::{fall, rise};

#[rustfmt::skip]
pub(super) const PERC: [Sound; 2] = [
    Sound { name: "swipe", play: swipe, drive: 1.49, length: 0.405 },
    Sound { name: "knock-thump", play: knock_thump, drive: 0.38, length: 0.276 },
];

const CLOTH: u64 = 131;
const GRIP: u64 = 132;
const TAP: u64 = 133;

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
