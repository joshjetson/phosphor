//! Dust Knock's one found sound: a pair of sticks.

use super::super::super::*;
use super::stage::{pulse, unit_area, Sound};

#[rustfmt::skip]
pub(super) const PERC: [Sound; 1] = [
    Sound { name: "sticks", play: sticks, drive: 0.71, length: 0.168 },
];

const TAP: u64 = 231;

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
    let snap = st.band[0].bp(st.noise(TAP)) * (-t / 0.0008).exp();
    wood * 0.5 + snap * 3.0
}
