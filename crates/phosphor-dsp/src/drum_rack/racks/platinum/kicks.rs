//! The kicks, A0 to B1, the bottom fifteen keys: short and punchy at the
//! bottom, long and deep at the top.
//!
//! Every glide here is a measured one: the fast drop as the head is struck
//! and the slow one as it relaxes, read off the zero crossings of a
//! character's references and fitted to two exponentials. A glide is a
//! character's, not any one recording's.

use super::super::super::*;
use super::super::acoustic::RETUNE_INTERVAL;
use super::super::room::Space;
use super::super::shapes::{fall, rise};
use super::stage::{lean, pulse, trim, unit_area, warm, Glide};
use super::Sound;

#[rustfmt::skip]
pub(super) const KICKS: [Sound; 15] = [
    Sound { name: "punch", play: punch, drive: 0.95, length: 0.16 },
    Sound { name: "knock", play: knock, drive: 1.3, length: 0.21 },
    Sound { name: "sub-thump", play: sub_thump, drive: 1.9, length: 0.19 },
    Sound { name: "round", play: round, drive: 1.15, length: 0.18 },
    Sound { name: "layered", play: layered, drive: 0.5, length: 0.17 },
    Sound { name: "felt-ping", play: felt_ping, drive: 0.6, length: 0.2 },
    Sound { name: "clicky", play: clicky, drive: 0.5, length: 0.23 },
    Sound { name: "slammed", play: slammed, drive: 1.5, length: 0.24 },
    Sound { name: "chirp", play: chirp, drive: 1.0, length: 0.28 },
    Sound { name: "dirty", play: dirty, drive: 0.95, length: 0.27 },
    Sound { name: "octave-sub", play: octave_sub, drive: 1.0, length: 0.28 },
    Sound { name: "air-push", play: air_push, drive: 1.6, length: 0.33 },
    Sound { name: "overdriven", play: overdriven, drive: 0.7, length: 0.32 },
    Sound { name: "long-boom", play: long_boom, drive: 1.0, length: 0.47 },
    Sound { name: "live-room", play: live_room, drive: 1.0, length: 0.56 },
];

// Noise tags: no two layers of one sound read the same noise.
const BEATER: u64 = 11;
const CLICK: u64 = 12;
const GRIT: u64 = 13;
const SHELL: u64 = 14;

/// The live-room kick's room: a wooden live room, early walls strong and a
/// tail that leaves the top of the kit ringing after the drum.
const LIVE_ROOM: Space = Space {
    taps: [(6.0, 0.5), (11.0, 0.42), (17.0, 0.33), (26.0, 0.25), (34.0, 0.2)],
    predelay: 0.0,
    rt60: 0.7,
    damp: 8_000.0,
    size: 1.1,
    early: 0.35,
    tail: 0.45,
};

/// A sine on the measured punchy glide, held while the limiter sits on it
/// and then let go, through a leaning saturator for its second harmonic,
/// with a soft beater click of band-passed noise.
fn punch(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 34.5, fast: 232.0, fast_tau: 0.0084, slow: 62.0, slow_tau: 0.072 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_200.0, 0.8, fs);
        st.band[1].set(1_000.0, 0.707, fs);
    }
    // The attack stands above the body, as a compressor with a slow attack
    // leaves it.
    let amp = rise(t, 0.0006)
        * (0.55 + 0.45 * (-t / 0.012).exp())
        * if t < 0.08 { 1.0 } else { fall(t - 0.08, 0.08) };
    let body = st.sine(0, GLIDE.at(t), fs) * amp;
    let n = st.noise(BEATER) * (-t / 0.0012).exp();
    let click = st.band[0].bp(n) + 0.4 * st.band[1].hp(n);
    lean(body, 1.1, 0.15) + click * 0.25
}

/// A struck membrane: five modes at a loose kick head's ratios, the lowest
/// settling high, all bent down by the strike as the tension relaxes, from a
/// short rounded beater, with the shell's air a fifth under it.
fn knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 67.0, fast: 211.0, fast_tau: 0.0068, slow: 64.0, slow_tau: 0.029 };
    const MODES: [(f64, f64, f64); 5] =
        [(1.0, 0.09, 1.0), (1.59, 0.04, 0.45), (2.14, 0.03, 0.3), (2.30, 0.025, 0.22), (2.65, 0.02, 0.15)];
    const BEAT: f64 = 0.002;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(BEAT, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_500.0, 0.707, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, MODES.len());
    }
    let beater = v.studio.band[0].lp(pulse(t, BEAT));
    let (head, _) = v.bank.tick(beater);
    // The shell's air, a fifth under the head.
    let air = v.studio.sine(0, GLIDE.end * 0.67, fs) * rise(t, 0.003) * fall(t, 0.15);
    warm(head * 1.3 + beater * 0.15 + air * 0.25, 1.6)
}

/// Self-modulated phase: the sine modulates its own phase, the index falling
/// to nothing in 20 ms, so the attack is warm harmonics with no click and the
/// body a pure sub on a long falling glide — slammed, and cut where the
/// sample ended.
fn sub_thump(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 20.0, fast: 174.0, fast_tau: 0.0134, slow: 48.0, slow_tau: 0.16 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(140.0, 0.707, fs);
        st.band[1].set(2_500.0, 0.707, fs);
    }
    let p = st.ramp(0, GLIDE.at(t), fs);
    let index = 0.8 * (-t / 0.02).exp();
    let y = (std::f64::consts::TAU * p + index * st.s[0]).sin();
    st.s[0] = y;
    let amp = rise(t, 0.002) * if t < 0.07 { 1.0 } else { fall(t - 0.07, 0.1) };
    let y = st.band[0].lp(warm(y * amp, 1.3));
    let tick = st.band[1].hp(st.noise(BEATER) * (-t / 0.0005).exp());
    (y + tick * 0.08) * trim(t, 0.17, 0.04)
}

/// Phase distortion: one oscillator whose phase runs fast through the first
/// part of each cycle and slow through the rest, which bends its sine toward
/// a saw — round, bright harmonics with no noise in them — and relaxes back
/// to a sine in a dozen milliseconds, on a long glide into the sub. Cut
/// where the sample ended.
fn round(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 18.0, fast: 141.0, fast_tau: 0.0165, slow: 45.0, slow_tau: 0.18 };
    let st = &mut v.studio;
    let p = st.ramp(0, GLIDE.at(t), fs);
    // Where the wave's peak falls in its cycle: a quarter of the way along
    // is a sine, and nearer the start is a sharper front.
    let knee = 0.25 - 0.2 * (-t / 0.012).exp();
    let bent = if p < knee { 0.25 * p / knee } else { 0.25 + 0.75 * (p - knee) / (1.0 - knee) };
    // The bend's bright front stands above the body, as a slow-attack
    // compressor leaves it.
    let amp = rise(t, 0.001) * (0.45 + 0.55 * (-t / 0.012).exp()) * if t < 0.1 { 1.0 } else { fall(t - 0.1, 0.1) };
    (std::f64::consts::TAU * bent).sin() * amp * trim(t, 0.19, 0.03)
}

/// Three samples stacked the way producers stacked them: a sub sine, a knock
/// of noise ringing a 160 Hz band, and a faint top click from a third kick
/// entirely.
fn layered(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const SUB: Glide = Glide { end: 48.0, fast: 60.0, fast_tau: 0.02, slow: 15.0, slow_tau: 0.1 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(160.0, 4.0, fs);
        st.band[1].set(4_500.0, 1.0, fs);
    }
    let sub = st.sine(0, SUB.at(t), fs) * rise(t, 0.004) * if t < 0.04 { 1.0 } else { fall(t - 0.04, 0.16) };
    let knock = st.band[0].bp(st.noise(SHELL) * fall(t, 0.05));
    let click = st.band[1].bp(st.noise(CLICK) * (-t / 0.0008).exp());
    sub * 0.8 + knock * 27.0 + click * 0.01
}

/// A felt beater ringing a resonant filter swept down the measured glide —
/// the head's one mode as a pinged two-pole, with the second mode of a slack
/// head a little above it — and everything over 400 Hz taken off, so there
/// is no click at all.
fn felt_ping(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 20.0, fast: 252.0, fast_tau: 0.0135, slow: 60.0, slow_tau: 0.177 };
    const Q: f64 = 12.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(400.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let felt = pulse(t, 0.003);
    let head = st.sweep[0].bandpass(felt, f, Q, fs);
    let slack = st.sweep[1].bandpass(felt, f * 1.52, 4.0, fs) * fall(t, 0.06);
    let x = st.band[0].lp(warm(head * 9.0 + slack * 4.0, 1.1));
    x * if t < 0.15 { 1.0 } else { fall(t - 0.15, 0.07) }
}

/// The body's sine with a plastic beater's click in front of it: an impulse
/// ringing four stiff, short, inharmonic modes high above the drum, the way
/// a hard beater patch reads on a close mic.
fn clicky(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 36.8, fast: 203.0, fast_tau: 0.0149, slow: 38.0, slow_tau: 0.099 };
    const PATCH: [(f64, f64); 4] = [(1_350.0, 1.0), (2_620.0, 0.7), (3_910.0, 0.5), (5_230.0, 0.35)];
    const TAP: f64 = 0.0004;
    if v.studio.n == 0 {
        for (k, &(hz, gain)) in PATCH.iter().enumerate() {
            v.bank.set(k, hz, 0.004, unit_area(TAP, fs), gain, 0.0, fs);
        }
    }
    let (patch, _) = v.bank.tick(pulse(t, TAP));
    let st = &mut v.studio;
    let amp = rise(t, 0.0008) * if t < 0.08 { 1.0 } else { fall(t - 0.08, 0.16) };
    let body = st.sine(0, GLIDE.at(t), fs) * amp;
    warm(body, 1.5) + patch * 5.0
}

/// A sine pushed just past full scale so its peaks flatten, the corners that
/// leaves taken off again by two low-passes at 75 Hz, and a beater's tick on
/// top: the slammed kick of the decade, all weight, on a glide that keeps
/// falling into the sub.
fn slammed(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 21.0, fast: 160.0, fast_tau: 0.0143, slow: 45.5, slow_tau: 0.137 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(75.0, 0.707, fs);
        st.band[1].set(75.0, 0.707, fs);
        st.band[2].set(2_000.0, 0.707, fs);
    }
    let amp = rise(t, 0.001) * if t < 0.07 { 1.0 } else { fall(t - 0.07, 0.15) };
    let square = (st.sine(0, GLIDE.at(t), fs) * 1.05).clamp(-1.0, 1.0) * amp;
    let once = st.band[0].lp(square);
    let tick = st.band[2].hp(st.noise(BEATER) * (-t / 0.0006).exp());
    (st.band[1].lp(once) * 1.4 + tick * 1.0) * trim(t, 0.23, 0.04)
}

/// A chirp: one sine whose pitch starts in the kilohertz and falls through
/// the measured glide into the sub in one sweep, so the click is the drum's
/// own pitch passing through the top rather than a noise laid on it.
fn chirp(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 38.8, fast: 271.6, fast_tau: 0.0076, slow: 117.0, slow_tau: 0.04 };
    let st = &mut v.studio;
    let zap = 3_500.0 * (-t / 0.0015).exp();
    let amp = rise(t, 0.0003) * if t < 0.11 { 1.0 } else { fall(t - 0.11, 0.15) };
    warm(st.sine(0, GLIDE.at(t) + zap, fs) * amp, 1.2) * trim(t, 0.34, 0.06)
}

/// The body ringing noise along with it — grit that rides the drum's own
/// waveform — band-passed into the low mids, a bright beater, and the lot
/// rounded off by a sine-shaped curve, the softest way a bus distorts.
fn dirty(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 40.0, fast: 250.0, fast_tau: 0.008, slow: 60.0, slow_tau: 0.06 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(160.0, 1.5, fs);
        st.band[1].set(5_000.0, 0.707, fs);
    }
    let amp = rise(t, 0.0008) * if t < 0.04 { 1.0 } else { fall(t - 0.04, 0.24) };
    let body = st.sine(0, GLIDE.at(t), fs) * amp;
    let grit = st.band[0].bp(st.noise(GRIT) * body.abs()) * 3.0;
    let click = st.band[1].hp(st.noise(CLICK) * (-t / 0.0015).exp());
    let x = body + grit + click * 1.5;
    (x * 0.6).sin() * trim(t, 0.27, 0.06)
}

/// An octave divider, the way a sub was added under a kick that had none: a
/// flip-flop that changes state at every rising zero crossing of a short
/// knock, so it runs at half the knock's pitch all the way down its glide,
/// rounded by two low-passes into a sub with a square's weight to it, and
/// a beater's tick on top.
fn octave_sub(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    // Twice the glide the references measure, which is the sub's.
    const KNOCK: Glide = Glide { end: 59.4, fast: 369.6, fast_tau: 0.0078, slow: 178.6, slow_tau: 0.047 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(100.0, 0.707, fs);
        st.band[1].set(100.0, 0.707, fs);
        st.band[2].set(1_500.0, 0.707, fs);
        // s[0]: the knock's last sample; s[1]: the flip-flop.
        st.s[1] = 1.0;
    }
    let knock = st.sine(0, KNOCK.at(t), fs);
    if st.s[0] < 0.0 && knock >= 0.0 {
        st.s[1] = -st.s[1];
    }
    st.s[0] = knock;
    let low = st.band[0].lp(st.s[1]);
    let sub = st.band[1].lp(low);
    let tick = st.band[2].hp(st.noise(BEATER) * (-t / 0.0007).exp());
    let amp = rise(t, 0.001) * if t < 0.12 { 1.0 } else { fall(t - 0.12, 0.16) };
    (sub * 1.4 + knock * 0.15 * fall(t, 0.02) + tick) * amp * trim(t, 0.27, 0.03)
}

/// The air the beater pushes — a 12 ms pressure pulse — and the body's sine
/// both through a two-pole at 160 Hz, then pumped: the louder the drum, the
/// more a compressor holds it, which leaves the tail fat.
fn air_push(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 48.0, fast: 144.0, fast_tau: 0.0214, slow: 59.0, slow_tau: 0.021 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(160.0, 0.6, fs);
    }
    let push = pulse(t, 0.012);
    let body = st.sine(0, GLIDE.at(t), fs) * if t < 0.04 { 1.0 } else { fall(t - 0.04, 0.26) };
    let x = st.band[0].lp(body + push * 0.6);
    // A compressor with a 5 ms attack and 80 ms release.
    st.compress(x, 0.005, 0.08, 1.2, 1.8, fs) * trim(t, 0.3, 0.05)
}

/// Two-operator FM at 1:1 with the index easing from 3.2 to a held 2.2, so
/// the drum carries its upper harmonics all the way down, then clipped: an
/// overdriven mid kick with its weight in the low mids and a hard beater.
fn overdriven(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 52.0, fast: 300.0, fast_tau: 0.005, slow: 40.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_000.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let modulator = st.sine(1, f, fs) * (2.2 + 1.0 * (-t / 0.03).exp());
    let p = st.ramp(0, f, fs);
    let y = (std::f64::consts::TAU * p + modulator).sin();
    let amp = rise(t, 0.0006) * if t < 0.08 { 1.0 } else { fall(t - 0.08, 0.26) };
    let beater = st.band[0].hp(st.noise(CLICK) * (-t / 0.002).exp());
    // The clip is the overdrive: odd harmonics, more the louder the drum.
    ((y * amp * 1.5).clamp(-1.0, 1.0) + beater * 1.5) * trim(t, 0.3, 0.04)
}

/// A long sub whose growl is a drive that eases off as it rings: struck it
/// stands up out of its own tail with a little edge, and it ends as a pure
/// sine — no click, half a second.
fn long_boom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 34.0, fast: 131.0, fast_tau: 0.031, slow: 33.0, slow_tau: 0.031 };
    let st = &mut v.studio;
    let amp = rise(t, 0.004) * fall(t, 0.5) * (0.5 + 0.5 * (-t / 0.015).exp());
    let drive = 1.0 + 1.5 * (-t / 0.03).exp();
    warm(st.sine(0, GLIDE.at(t), fs) * amp, drive) * trim(t, 0.48, 0.06)
}

/// A kit kick in a live room: three membrane modes struck by a felt beater,
/// the shell's own knock, and the room the microphones heard, which carries
/// the drum's top on after it.
fn live_room(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 54.0, fast: 90.0, fast_tau: 0.006, slow: 20.0, slow_tau: 0.04 };
    const MODES: [(f64, f64, f64); 3] = [(1.0, 0.3, 1.0), (1.47, 0.12, 0.5), (2.09, 0.08, 0.3)];
    const BEAT: f64 = 0.003;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(BEAT, fs), gain, 0.0, fs);
        }
        v.era.room.tune(&LIVE_ROOM, fs);
        v.studio.band[0].set(1_800.0, 0.8, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, MODES.len());
    }
    let (head, _) = v.bank.tick(pulse(t, BEAT));
    let shell = v.studio.band[0].bp(v.studio.noise(SHELL) * fall(t, 0.03));
    let dry = head * 1.2 + shell * 1.2;
    warm(dry + v.era.room.tick(dry), 1.2) * trim(t, 0.52, 0.08)
}
