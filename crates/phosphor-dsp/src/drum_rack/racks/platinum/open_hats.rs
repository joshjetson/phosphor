//! The open hats, C7 to C8, the top thirteen keys: the shortest at the
//! bottom, a long wash at the top. Any hat chokes a ringing one — the kit
//! has one hi-hat.
//!
//! Half of the era's open hats were cut short in the sampler and the other
//! half let ring, and both are here: the gated ones hold and then stop over
//! a few tens of milliseconds, the natural ones fade on their own.

use super::super::super::*;
use super::super::modal::plate_ratio;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim};
use super::Sound;

#[rustfmt::skip]
pub(super) const OPEN_HATS: [Sound; 13] = [
    Sound { name: "trashy-ring", play: trashy_ring, drive: 0.47, length: 0.23 },
    Sound { name: "gated-bands", play: gated_bands, drive: 1.08, length: 0.22 },
    Sound { name: "high-modes", play: high_modes, drive: 0.69, length: 0.35 },
    Sound { name: "pulse-metal", play: pulse_metal, drive: 1.9, length: 0.4 },
    Sound { name: "gated-plates", play: gated_plates, drive: 0.9, length: 0.37 },
    Sound { name: "swell", play: swell, drive: 1.7, length: 0.37 },
    Sound { name: "air-tail", play: air_tail, drive: 0.9, length: 0.58 },
    Sound { name: "loose-plates", play: loose_plates, drive: 1.0, length: 0.67 },
    Sound { name: "cascade", play: cascade, drive: 1.0, length: 0.67 },
    Sound { name: "trash-fm", play: trash_fm, drive: 0.77, length: 0.81 },
    Sound { name: "band-layers", play: band_layers, drive: 0.3, length: 1.0 },
    Sound { name: "dual-comb", play: dual_comb, drive: 1.57, length: 1.15 },
    Sound { name: "wash", play: wash, drive: 0.9, length: 1.09 },
];

const METAL: u64 = 51;
const AIR: u64 = 52;
const TICK: u64 = 53;
const SPARK: u64 = 54;

/// The wash's plate: long, bright, all tail.
const WASH: Space = Space {
    taps: [(1.0, 0.0); 5],
    predelay: 0.004,
    rt60: 3.2,
    damp: 13_000.0,
    size: 1.37,
    early: 0.0,
    tail: 0.9,
};

/// Noise ring-modulated by two sines a tritone and a bit apart, through low
/// bands with a little top: a cheap, trashy open hat that is half clank,
/// faded out early.
fn trashy_ring(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_800.0, 0.8, fs);
        st.band[1].set(1_100.0, 1.2, fs);
        st.band[2].set(5_000.0, 0.707, fs);
    }
    let ring = st.sine(0, 587.0, fs) * st.sine(1, 845.0, fs);
    let n = st.pink(METAL) * (0.4 + ring) * rise(t, 0.0005) * fall(t, 0.3);
    (st.band[0].bp(n) + 1.5 * st.band[1].bp(n) + 1.0 * st.band[2].hp(n)) * 2.5 * trim(t, 0.15, 0.12)
}

/// Three bands of noise at 4, 7 and 10 kHz, the stroke above the ring it
/// leaves, held open and then cut in 30 ms at 190: a gated open hat.
fn gated_bands(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_000.0, 1.2, fs);
        st.band[1].set(7_000.0, 1.2, fs);
        st.band[2].set(10_000.0, 1.0, fs);
    }
    // The stroke stands above the ring it leaves.
    let n = st.noise(METAL) * rise(t, 0.0005) * (0.3 + 0.7 * (-t / 0.02).exp()) * fall(t, 0.9);
    (st.band[0].bp(n) * 0.6 + st.band[1].bp(n) + st.band[2].bp(n) * 0.2) * trim(t, 0.19, 0.03)
}

/// Six modes from 7 to 13 kHz, ringing on after a fast fizz of noise above
/// 8 kHz: bright at the front, glassy in the tail.
fn high_modes(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [f64; 6] = [7_100.0, 8_300.0, 9_400.0, 10_700.0, 11_900.0, 13_200.0];
    if v.studio.n == 0 {
        for (k, &hz) in MODES.iter().enumerate() {
            v.bank.set(k, hz, 0.2, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(8_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(TICK) * (-t / 0.002).exp();
    let (glass, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let fizz = st.band[0].hp(st.noise(METAL)) * rise(t, 0.0004) * fall(t, 0.2);
    fizz + glass * 0.05
}

/// Six pulse waves at inharmonic pitches — not the 808's six, and not
/// squares — summed and band-passed into a dark metal, held, then gated.
fn pulse_metal(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PITCHES: [f64; 6] = [731.0, 1_033.0, 1_297.0, 1_559.0, 1_847.0, 2_161.0];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(4_800.0, 1.0, fs);
        st.band[2].set(9_000.0, 0.707, fs);
    }
    let mut metal = 0.0;
    for (k, &hz) in PITCHES.iter().enumerate() {
        metal += if st.ramp(k, hz, fs) < 0.3 { 1.0 } else { -0.43 };
    }
    let x = (metal / 6.0 + st.noise(METAL) * 0.3) * rise(t, 0.0005) * fall(t, 0.9);
    let high = st.band[0].hp(x);
    let metal = st.band[1].bp(high);
    st.band[2].lp(metal) * 1.5 * trim(t, 0.3, 0.12)
}

/// Two plates loose on the stand: twenty modes of a hat excited by a short
/// burst and their own wash, held open and gated at 340 ms — the classic cut
/// open hat.
fn gated_plates(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 20;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 3_800.0 * plate_ratio(k, 0.5, 1.0);
            v.bank.set(k, hz, 0.6, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(5_000.0, 0.707, fs);
        v.studio.band[1].set(8_000.0, 1.2, fs);
        v.studio.band[2].set(10_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(TICK) * (-t / 0.003).exp();
    let (plates, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let n = st.pink(METAL) * rise(t, 0.0005) * (0.3 + 0.7 * (-t / 0.02).exp()) * fall(t, 1.0);
    let wash = st.band[0].hp(n) * 0.5 + st.band[1].bp(n);
    st.band[2].lp(plates * 0.02 + wash * 2.5) * trim(t, 0.34, 0.03)
}

/// Air that swells in over 100 ms rather than striking — the open hat
/// played with the foot lifting — and is cut at 360 ms.
fn swell(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(6_000.0, 0.707, fs);
        st.band[1].set(9_000.0, 1.0, fs);
        st.band[2].set(12_000.0, 0.707, fs);
    }
    let n = st.noise(METAL) * rise(t, 0.1) * fall(t, 0.35);
    let air = st.band[0].hp(n) * 0.7 + st.band[1].bp(n);
    st.band[2].lp(air) * trim(t, 0.35, 0.04)
}

/// A bright hit and, far under it, a long thin tail of air above 10 kHz that
/// is still there a second later.
fn air_tail(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_500.0, 0.707, fs);
        st.band[1].set(10_000.0, 0.707, fs);
        st.band[2].set(12_000.0, 1.0, fs);
    }
    let pink = st.pink(METAL);
    let hit = st.band[0].hp(pink) * 2.5 * rise(t, 0.0004) * fall(t, 0.3);
    let tail = st.band[1].hp(st.noise(AIR)) * fall(t, 1.1);
    hit + tail * 0.1 + 0.3 * st.band[2].bp(hit)
}

/// The physics of an open hat: two plates, twenty-four modes, rattling
/// against each other through the snare wires' contact model
/// ([`super::super::modal::Wires`]) — the rattle is the plates landing, not
/// an envelope.
fn loose_plates(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 24;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 2_900.0 * plate_ratio(k, 0.62, 1.2);
            v.bank.set(k, hz, 0.35 - 0.008 * k as f64, 1.0, 1.0, 1.0, fs);
        }
        v.wires.arm(0.2);
        v.studio.band[0].set(6_000.0, 0.9, fs);
        v.studio.band[1].set(5_000.0, 0.707, fs);
        v.studio.band[2].set(300.0, 0.707, fs);
        v.studio.band[3].set(10_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(TICK) * (-t / 0.002).exp();
    let (plates, far) = v.bank.tick(burst);
    let bulk = v.studio.band[2].lp(far);
    let rattle = v.wires.tick(bulk * 4.0, 1.0 / fs);
    let st = &mut v.studio;
    let wash = st.band[1].hp(st.noise(AIR)) * fall(t, 0.75);
    let contact = st.band[0].bp(st.noise(METAL) * rattle);
    st.band[3].lp(plates * 0.01 + wash * 0.6 + contact * 0.02 * fall(t, 0.7))
}

/// Forty modes from 4 to 17 kHz, each passing some of its ring up to the
/// mode two above it — the coupling that lets a struck cymbal's energy climb
/// — so the hit blooms into its top rather than fading from it, over a
/// spark of air, and cut where the sample ends.
fn cascade(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 40;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 4_000.0 * plate_ratio(k, 0.4, 1.0);
            v.bank.set(k, hz, 0.45 + 0.004 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.bank.couple(2, 0.4);
        v.studio.band[0].set(6_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(TICK) * (-t / 0.0015).exp();
    let (metal, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let spark = st.band[0].hp(st.noise(SPARK)) * rise(t, 0.0004) * (0.3 + 0.7 * (-t / 0.02).exp()) * fall(t, 0.7);
    (metal * 0.02 + spark) * trim(t, 0.56, 0.16)
}

/// Three FM pairs at low, inharmonic carriers and a high index: a thin trashy
/// cymbal more than a hat, with its weight down in the low mids and a
/// little of the stand's low rumble.
fn trash_fm(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PAIRS: [(f64, f64); 3] = [(297.0, 1.37), (461.0, 2.41), (733.0, 3.19)];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(40.0, 0.707, fs);
        st.band[1].set(6_000.0, 0.707, fs);
        st.band[2].set(150.0, 1.0, fs);
    }
    let index = 7.0 * (0.7 + 0.3 * (-t / 0.1).exp());
    let mut metal = 0.0;
    for (k, &(carrier, ratio)) in PAIRS.iter().enumerate() {
        let m = st.sine(k + 3, carrier * ratio, fs) * index;
        let p = st.ramp(k, carrier, fs);
        metal += (std::f64::consts::TAU * p + m).sin();
    }
    let x = (metal / 3.0) * rise(t, 0.001) * fall(t, 0.85);
    let air = st.band[1].hp(st.noise(AIR)) * fall(t, 0.6);
    let body = st.band[2].bp(st.noise(TICK)) * fall(t, 0.5);
    st.band[0].hp(x) + air * 0.5 + body * 8.0
}

/// The spectrum written over time: five bands of noise from 5 to 11 kHz,
/// each falling at its own rate, the middle of the band ringing longest,
/// under the stroke that started them.
fn band_layers(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const LAYERS: [(f64, f64, f64); 5] =
        [(5_000.0, 0.9, 0.6), (6_500.0, 1.0, 0.9), (7_500.0, 1.15, 1.0), (9_000.0, 1.2, 0.8), (11_000.0, 1.0, 0.5)];
    let st = &mut v.studio;
    if st.n == 0 {
        for (k, &(hz, _, _)) in LAYERS.iter().enumerate() {
            st.band[k].set(hz, 1.6, fs);
        }
    }
    let n = st.noise(METAL) * rise(t, 0.0006);
    let mut x = 0.0;
    for (k, &(_, decay, gain)) in LAYERS.iter().enumerate() {
        x += st.band[k].bp(n) * fall(t, decay) * gain;
    }
    x * (1.0 + 1.5 * (-t / 0.005).exp()) * 1.2
}

/// Noise through two feedback combs sharing one line, 0.31 and 0.47 ms
/// long: their rings beat against each other into a dark, shimmering metal,
/// its top rolled off at 8 kHz, that fades over a second.
fn dual_comb(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 0.707, fs);
        st.band[1].set(4_500.0, 0.6, fs);
        st.band[2].set(8_000.0, 0.707, fs);
    }
    let n = st.noise(METAL) * rise(t, 0.0005) * fall(t, 1.1);
    let near = st.line.read_frac(0.00031 * fs - 1.0, st.n);
    let far = st.line.read_frac(0.00047 * fs - 1.0, st.n);
    let y = n + 0.45 * near + 0.4 * far;
    st.line.write(y);
    let high = st.band[0].hp(y);
    let metal = st.band[1].bp(high);
    st.band[2].lp(metal) * 0.9
}

/// One stroke into a long, bright plate: the stick and a short splash dry,
/// and then the wash that the plate makes of them, for two seconds.
fn wash(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.era.room.tune(&WASH, fs);
        v.studio.band[0].set(5_000.0, 0.707, fs);
        v.studio.band[1].set(5_000.0, 0.707, fs);
    }
    let st = &mut v.studio;
    let pink = st.pink(METAL);
    let splash = st.band[0].hp(pink) * 2.5 * rise(t, 0.0005) * fall(t, 0.15) + pulse(t, 0.0002) * 0.5;
    let send = st.band[1].hp(splash);
    splash * 0.25 + v.era.room.tick(send) * 2.5
}
