//! The cymbals, the top nine keys: seven crashes from E7, the splash at the
//! bottom and a slow mallet swell at the top, then the two rides on B7 and
//! C8. Nothing cuts a cymbal: they ring over each other as real ones do.
//!
//! What makes one crash another is the metal and how it is set going: a
//! thin plate's forty modes, a china's trash, an FM metal, a cymbal whose
//! energy climbs into its top, the room a crash was recorded in, a roll
//! with soft mallets. Each recipe is one of those.

use super::super::super::*;
use super::super::acoustic::plate_ratio;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim, unit_area, warm};
use super::Sound;

#[rustfmt::skip]
pub(super) const CRASHES: [Sound; 7] = [
    Sound { name: "splash", play: splash, drive: 0.78, length: 0.67 },
    Sound { name: "china", play: china, drive: 0.62, length: 1.52 },
    Sound { name: "fm-crash", play: fm_crash, drive: 1.43, length: 1.58 },
    Sound { name: "bloom", play: bloom, drive: 1.79, length: 2.18 },
    Sound { name: "crash", play: crash, drive: 1.43, length: 2.3 },
    Sound { name: "hall-crash", play: hall_crash, drive: 0.96, length: 2.95 },
    Sound { name: "mallet-swell", play: mallet_swell, drive: 0.59, length: 5.0 },
];

#[rustfmt::skip]
pub(super) const RIDES: [Sound; 2] = [
    Sound { name: "ping-ride", play: ping_ride, drive: 0.69, length: 0.77 },
    Sound { name: "bell-ride", play: bell_ride, drive: 0.34, length: 2.25 },
];

/// The crash and the ride the kit names. The crash is the one built for the
/// largest crash character, and measures second nearest the middle of all
/// the crashes. The ride is the bow's ping: the bell ride measures nearer the
/// middle of the few ride references, but a ride part is played on the bow,
/// and a sequencer row of bells on every eighth is not what anyone means.
pub(super) const CRASH: &str = "crash";
pub(super) const RIDE: &str = "ping-ride";

// Noise tags: no two layers of one sound read the same noise.
const STICK: u64 = 61;
const WASH: u64 = 62;
const TRASH: u64 = 63;
const AIR: u64 = 64;
const ROLL: u64 = 65;

/// The hall a crash was recorded in: a long, fairly bright tail and little
/// of its early walls.
const HALL: Space = Space {
    taps: [(17.0, 0.12), (31.0, 0.1), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0)],
    predelay: 0.012,
    rt60: 5.5,
    damp: 6_000.0,
    size: 1.3,
    early: 0.3,
    tail: 0.9,
};

/// A thin, small plate: forty modes packed between 2.7 and 11 kHz, struck by
/// a short burst of noise, with a breath of air around 7 kHz swelling in
/// over 30 ms between them, and cut short at two thirds of a second where
/// the sample ended.
fn splash(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 40;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 2_700.0 * plate_ratio(k, 0.4, 2.0);
            v.bank.set(k, hz, 0.28 - 0.003 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(4_500.0, 0.707, fs);
        v.studio.band[1].set(7_000.0, 1.0, fs);
        v.studio.band[2].set(11_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(STICK) * (-t / 0.0012).exp();
    let (metal, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let air = st.band[1].bp(st.noise(AIR)) * rise(t, 0.03) * fall(t, 0.85);
    let x = st.band[0].hp(metal) * 0.035 + air * 1.0;
    st.band[2].lp(x) * trim(t, 0.6, 0.15)
}

/// A china's trash: pink noise ring-modulated by two detuned square waves a
/// little under a tritone apart, through a resonance at 3 kHz and a soft
/// clip — the uneven, honking middle a china has, and nothing on top — the
/// stroke standing above the ring it leaves, cut at a second and a half.
fn china(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_100.0, 2.2, fs);
        st.band[1].set(4_300.0, 1.4, fs);
        st.band[2].set(5_500.0, 0.707, fs);
        st.band[3].set(900.0, 0.707, fs);
    }
    let a = if st.ramp(0, 1_123.0, fs) < 0.5 { 1.0 } else { -1.0 };
    let b = if st.ramp(1, 1_571.0, fs) < 0.5 { 1.0 } else { -1.0 };
    let n = st.pink(TRASH) * (0.5 + 0.5 * a * b);
    let stroke = 0.45 + 0.55 * (-t / 0.1).exp();
    let x = (st.band[0].bp(n) * 1.2 + st.band[1].bp(n) * 0.8) * rise(t, 0.0008) * stroke * fall(t, 2.0);
    let honk = warm(x, 1.2);
    let dark = st.band[2].lp(honk);
    st.band[3].hp(dark) * trim(t, 1.45, 0.12)
}

/// Two-operator FM at an inharmonic 1 : 1.414, the index falling slowly so
/// the metal thins as it rings, under a band of noise around 7 kHz that
/// swells in over 30 ms and outlasts it a little: a bright, glassy crash.
fn fm_crash(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(7_000.0, 0.9, fs);
        st.band[1].set(1_500.0, 0.707, fs);
        st.band[2].set(11_000.0, 0.707, fs);
    }
    let index = 2.0 + 3.0 * (-t / 0.25).exp();
    let m = st.sine(1, 2_687.0, fs) * index;
    let p = st.ramp(0, 1_901.0, fs);
    let stroke = 0.55 + 0.45 * (-t / 0.03).exp();
    let metal = (std::f64::consts::TAU * p + m).sin() * rise(t, 0.0008) * stroke * fall(t, 1.3);
    let wash = st.band[0].bp(st.noise(WASH)) * rise(t, 0.03) * stroke * fall(t, 1.7);
    let x = st.band[1].hp(metal * 0.3 + wash);
    st.band[2].lp(x)
}

/// Forty modes from 1.1 kHz, each passing nearly all of its ring up to the
/// mode above it, struck only in the lowest eight by a soft, dark burst: the
/// energy climbs into the cymbal's top over the first fifth of a second, and
/// a band of wash around 5.5 kHz swells with it, under a bright tick at the
/// front.
fn bloom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 40;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 1_100.0 * plate_ratio(k, 0.62, 1.0);
            let drive = if k < 8 { 1.0 } else { 0.0 };
            v.bank.set(k, hz, 1.0 - 0.01 * k as f64, drive, 0.3 + 0.015 * k as f64, 0.0, fs);
        }
        v.bank.couple(1, 0.95);
        v.studio.band[0].set(2_500.0, 0.707, fs);
        v.studio.band[1].set(2_000.0, 0.707, fs);
        v.studio.band[2].set(5_500.0, 0.8, fs);
        v.studio.band[3].set(8_500.0, 1.2, fs);
    }
    let st = &mut v.studio;
    let felt = st.band[0].lp(st.noise(STICK) * (-t / 0.004).exp());
    // The wash swells as the modes climb, and outlasts them a little.
    let wash = st.band[2].bp(st.noise(WASH)) * rise(t, 0.19) * fall(t, 1.9);
    let tick = st.band[3].bp(st.noise(AIR)) * (-t / 0.004).exp();
    let (metal, _) = v.bank.tick(felt);
    v.studio.band[1].hp(metal) * 0.05 + wash * 0.9 + tick * 0.8
}

/// The crash of the decade's records: forty plate modes from 420 Hz struck
/// by the stick's tip, the noise wash the modes cannot make on their own
/// falling a little slower than the metal, and the tick of the stick on top.
fn crash(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 40;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 420.0 * plate_ratio(k, 1.25, 1.0);
            v.bank.set(k, hz, 1.1 - 0.012 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.bank.couple(3, 0.3);
        v.studio.band[0].set(1_500.0, 0.707, fs);
        v.studio.band[1].set(3_000.0, 0.6, fs);
        v.studio.band[2].set(9_000.0, 0.707, fs);
    }
    let burst = v.studio.noise(STICK) * (-t / 0.001).exp();
    let (metal, _) = v.bank.tick(burst);
    let st = &mut v.studio;
    let wash = st.band[1].bp(st.noise(WASH)) * rise(t, 0.002) * fall(t, 2.6);
    let tick = st.band[0].hp(st.noise(AIR)) * (-t / 0.004).exp();
    st.band[2].lp(metal * 0.02 + wash * 0.5 + tick * 0.4)
}

/// A big, loose crash swinging on its stand in a hall: a wash of noise that
/// holds for a moment, crackling — its level jumping from one moment to the
/// next as the loose metal chatters — and rocking as the cymbal swings
/// toward and away from the microphone, a faint low ring at 670 Hz, and the
/// hall's long tail carrying it on.
fn hall_crash(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    if v.studio.n == 0 {
        v.era.room.tune(&HALL, fs);
        v.studio.band[0].set(4_200.0, 0.707, fs);
        v.studio.band[1].set(670.0, 6.0, fs);
        v.studio.band[2].set(10_000.0, 0.707, fs);
        v.studio.band[3].set(35.0, 0.707, fs);
    }
    let st = &mut v.studio;
    // Two slow sways, not in step: the swing of the cymbal on its stand.
    let swing = 1.0 + 0.45 * st.sine(0, 4.7, fs) * st.sine(1, 2.9, fs);
    // The chatter: slow noise squared, mostly small and now and then large.
    let flicker = st.band[3].lp(st.noise(ROLL)) * 18.0;
    let chatter = 0.5 + flicker * flicker;
    let n = st.pink(WASH) * rise(t, 0.005) * fall(t, 2.6) * swing * chatter;
    let wash = st.band[0].hp(n) * 2.0;
    let wash = st.band[2].lp(wash);
    // The low ring is close to the microphone; the hall hears only the wash.
    let ring = st.band[1].bp(st.noise(STICK) * (-t / 0.003).exp()) * 1.2;
    wash + ring + v.era.room.tick(wash) * 1.6
}

/// A roll on soft mallets: strikes every 40 ms or so, a little uneven,
/// growing for nearly a second into forty slow plate modes from 300 Hz and
/// stirring a wash around 5 kHz that grows with them; both carry the swell
/// on for four seconds after the last stroke, and it is cut at five where
/// the sample ended.
fn mallet_swell(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: usize = 40;
    const ROLL_END: f64 = 0.95;
    if v.studio.n == 0 {
        for k in 0..MODES {
            let hz = 300.0 * plate_ratio(k, 1.3, 1.0);
            v.bank.set(k, hz, 2.2 - 0.03 * k as f64, 1.0, 1.0, 0.0, fs);
        }
        v.studio.band[0].set(6_000.0, 0.707, fs);
        v.studio.band[1].set(1_500.0, 0.707, fs);
        v.studio.band[2].set(5_000.0, 0.7, fs);
        // s[0]: when the next stroke lands.
        v.studio.s[0] = 0.0;
    }
    let st = &mut v.studio;
    // A stroke lands when its time comes; the next is 35 to 45 ms on.
    let mut strike = 0.0;
    if t < ROLL_END && t >= st.s[0] {
        strike = 0.15 + 0.85 * (t / ROLL_END).powi(2);
        st.s[0] = t + 0.035 + 0.01 * st.uniform(ROLL);
    }
    let felt = st.band[0].lp(st.noise(STICK) * strike * 40.0);
    // The wash the roll keeps stirring, growing with it.
    let swell = if t < ROLL_END { 0.15 + 0.85 * (t / ROLL_END).powi(2) } else { fall(t - ROLL_END, 3.8) };
    let wash = st.band[2].bp(st.noise(WASH)) * swell;
    let (metal, _) = v.bank.tick(felt);
    (v.studio.band[1].hp(metal) * 0.004 + wash * 0.5) * trim(t, 5.2, 0.4)
}

/// The stick on a ride: a handful of strong, high partials that ping for
/// half a second over a quieter, brighter wash, and the tip's click at the
/// front — the stroke clear above the cymbal.
fn ping_ride(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const PINGS: [(f64, f64); 8] = [
        (3_420.0, 1.0),
        (4_310.0, 0.8),
        (4_870.0, 0.55),
        (5_960.0, 1.0),
        (6_730.0, 0.9),
        (2_710.0, 0.3),
        (8_150.0, 0.5),
        (9_420.0, 0.2),
    ];
    const TIP: f64 = 0.0003;
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in PINGS.iter().enumerate() {
            v.bank.set(k, hz, 0.4 + 0.05 * (k % 3) as f64, unit_area(TIP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(6_000.0, 0.707, fs);
        v.studio.band[1].set(5_500.0, 1.0, fs);
    }
    let tip = pulse(t, TIP);
    let (ping, _) = v.bank.tick(tip);
    let st = &mut v.studio;
    let click = st.band[0].hp(st.tilted(STICK)) * (-t / 0.0015).exp();
    let wash = st.band[1].bp(st.noise(WASH)) * rise(t, 0.003) * fall(t, 1.0);
    ping * 0.5 + click * 1.5 + wash * 0.3
}

/// The ride's bell: five bell partials on an 830 Hz fundamental, the upper
/// ones strongest, struck hard with the shoulder of the stick, an FM shimmer
/// and a band of noise above them for the bow's wash, cut at 2.2 seconds
/// where the sample ended.
fn bell_ride(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BELL: [(f64, f64, f64); 5] =
        [(1.0, 1.8, 0.6), (2.01, 1.7, 0.5), (2.76, 1.6, 0.8), (3.93, 1.4, 1.0), (5.41, 1.2, 0.8)];
    const SHOULDER: f64 = 0.0002;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in BELL.iter().enumerate() {
            v.bank.set(k, 830.0 * ratio, ring, unit_area(SHOULDER, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(3_000.0, 0.707, fs);
        v.studio.band[1].set(5_500.0, 0.6, fs);
        v.studio.band[2].set(12_000.0, 0.707, fs);
    }
    let (bell, _) = v.bank.tick(pulse(t, SHOULDER));
    let st = &mut v.studio;
    let m = st.sine(1, 3_811.0, fs) * (1.5 + 2.0 * (-t / 0.3).exp());
    let p = st.ramp(0, 2_457.0, fs);
    let shimmer = (std::f64::consts::TAU * p + m).sin() * rise(t, 0.001) * fall(t, 1.6);
    let tip = st.band[0].hp(st.tilted(STICK)) * (-t / 0.0015).exp();
    let tick = st.band[2].lp(tip);
    let wash = st.band[1].bp(st.noise(WASH)) * rise(t, 0.002) * fall(t, 2.6);
    (bell * 0.4 + shimmer * 0.15 + wash * 0.8 + tick * 8.0) * trim(t, 2.15, 0.2)
}
