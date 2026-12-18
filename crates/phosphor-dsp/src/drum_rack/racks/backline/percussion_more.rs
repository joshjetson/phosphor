//! The longer half of the percussion run, fourteen keys up to its top: a low
//! frame drum's thump at the bottom, then a shekere, conga, block, a
//! falling drop, a clay pot, tabla, a finger cymbal, a vibraslap, a tongue
//! drum, a rain stick, sleigh bells, a friction drum, and a taiko at the top.
//!
//! Every one is a different instrument and so a different structure: a
//! struck membrane on a modal bank, beads as random grains, a resonator
//! blown by the palm, a burst train into a box, a friction oscillator under
//! a formant. Nothing here is one drum at several settings.

use super::super::super::*;
use super::super::acoustic::{BESSEL_ZERO, RETUNE_INTERVAL};
use super::super::shapes::{fall, rise};
use super::stage::{pulse, trim, unit_area, warm, Glide};
use super::Sound;

#[rustfmt::skip]
pub(super) const SOUNDS: [Sound; 14] = [
    Sound { name: "frame-thump", play: frame_thump, drive: 0.55, length: 0.25 },
    Sound { name: "shekere", play: shekere, drive: 1.0, length: 0.27 },
    Sound { name: "tumba", play: tumba, drive: 0.52, length: 0.27 },
    Sound { name: "temple-block", play: temple_block, drive: 0.3, length: 0.2 },
    Sound { name: "droplet", play: droplet, drive: 0.74, length: 0.29 },
    Sound { name: "udu", play: udu, drive: 0.78, length: 0.33 },
    Sound { name: "tabla", play: tabla, drive: 0.35, length: 0.29 },
    Sound { name: "ching", play: ching, drive: 0.79, length: 0.37 },
    Sound { name: "vibraslap", play: vibraslap, drive: 0.3, length: 0.48 },
    Sound { name: "tongue", play: tongue, drive: 0.43, length: 0.6 },
    Sound { name: "rain-stick", play: rain_stick, drive: 0.15, length: 0.8 },
    Sound { name: "sleigh-bells", play: sleigh_bells, drive: 0.11, length: 0.88 },
    Sound { name: "cuica", play: cuica, drive: 0.4, length: 0.93 },
    Sound { name: "taiko", play: taiko, drive: 0.48, length: 1.12 },
];

// Noise tags: no two layers of one sound read the same noise.
const SLAP: u64 = 71;
const BEAD: u64 = 72;
const SIZE: u64 = 73;
const SKIN: u64 = 74;
const AIR: u64 = 75;
const RATTLE: u64 = 76;
const PITCH: u64 = 77;

/// The share of a struck sound that stands above its body at the strike and
/// is gone in `tau`: how a hand drum's first few milliseconds read louder
/// than the ring they leave.
fn accent(t: f64, body: f64, tau: f64) -> f64 {
    body + (1.0 - body) * (-t / tau).exp()
}

/// A low frame drum struck with the flat of the hand: a sine falling onto
/// 55 Hz with a slack second mode over it, the strike standing above the
/// ring, and the palm's slap — a few milliseconds of noise through a band
/// at 1.4 kHz and everything above 600 Hz — in front.
fn frame_thump(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 55.0, fast: 80.0, fast_tau: 0.006, slow: 20.0, slow_tau: 0.04 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_400.0, 0.9, fs);
        st.band[1].set(600.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let body = st.sine(0, f, fs) + 0.6 * st.sine(1, f * 1.6, fs) * fall(t, 0.12);
    let n = st.noise(SLAP) * (-t / 0.005).exp();
    let slap = st.band[0].bp(n) + st.band[1].hp(n) * 0.5;
    warm(body * rise(t, 0.001) * accent(t, 0.6, 0.012) * fall(t, 0.3), 1.4) + slap * 1.2
}

/// A shekere, beads netted round a gourd: a stream of random grains, dense at the turn of the
/// hand and thinning as it stops, each a click of random size, rung through
/// two broad resonances at 3 and 5.5 kHz with the low end cut away and the
/// air above 9 kHz rolled off.
fn shekere(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(3_000.0, 1.6, fs);
        st.band[1].set(5_500.0, 1.4, fs);
        st.band[2].set(2_000.0, 0.707, fs);
        st.band[3].set(9_000.0, 0.707, fs);
    }
    // The grains thin and soften together, so their energy falls three
    // times as fast as the hand.
    let density = rise(t, 0.025) * fall(t, 0.35);
    let x = st.band[2].hp(st.grain(BEAD, 14_000.0, density, fs));
    let beads = st.band[0].bp(x) * 1.3 + st.band[1].bp(x);
    st.band[3].lp(beads)
}

/// A tumba, the low conga: six modes of a membrane at the ideal head's
/// ratios, struck with a cupped hand that holds the head near 220 Hz for
/// the first tens of milliseconds before it settles at 112, the upper modes
/// strong, and the skin's slap on top.
fn tumba(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 112.0, fast: 60.0, fast_tau: 0.01, slow: 55.0, slow_tau: 0.07 };
    const RING: [f64; 6] = [0.13, 0.08, 0.06, 0.06, 0.04, 0.035];
    const BEAT: f64 = 0.002;
    if v.studio.n == 0 {
        for (k, &ring) in RING.iter().enumerate() {
            let ratio = BESSEL_ZERO[k] / BESSEL_ZERO[0];
            let gain = if k == 0 { 1.0 } else { 0.9 / (1.0 + 0.3 * k as f64) };
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(BEAT, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_200.0, 1.1, fs);
        v.studio.band[1].set(700.0, 1.0, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, RING.len());
    }
    let (head, _) = v.bank.tick(pulse(t, BEAT));
    let st = &mut v.studio;
    let n = st.noise(SKIN) * (-t / 0.007).exp();
    let slap = st.band[0].bp(n) + st.band[1].bp(n) * 0.8;
    warm(head * 1.5 * accent(t, 0.5, 0.015), 1.2) + slap * 1.4
}

/// A temple block: a hollow wooden shell, struck hard. A 0.3 ms tap rings
/// the shell's cavity at 1.9 kHz, two stiff wooden modes above it and the
/// body's knock below, under the stick's own crack — and the air inside the
/// shell, a band of noise at 2.6 kHz that rings on after the wood.
fn temple_block(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 4] =
        [(1_885.0, 0.12, 0.6), (4_920.0, 0.04, 0.8), (3_150.0, 0.03, 0.6), (620.0, 0.06, 0.35)];
    const TAP: f64 = 0.0003;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, hz, ring, unit_area(TAP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_000.0, 0.707, fs);
        v.studio.band[1].set(2_600.0, 2.5, fs);
    }
    let (wood, _) = v.bank.tick(pulse(t, TAP));
    let st = &mut v.studio;
    let crack = st.band[0].hp(st.noise(SLAP)) * (-t / 0.002).exp();
    let hollow = st.band[1].bp(st.noise(SKIN)) * fall(t, 0.28);
    wood * 1.2 + crack * 5.0 + hollow * 0.5
}

/// A drop into water, played as a synth percussion: one sine whose pitch
/// falls from 3 kHz onto 1.05 kHz in ten milliseconds, its strike standing
/// well above the tail it leaves, folded once to give it a few harmonics,
/// with no noise at all.
fn droplet(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    let f = 1_050.0 + 2_000.0 * (-t / 0.01).exp();
    let y = st.sine(0, f, fs) * rise(t, 0.0003) * accent(t, 0.12, 0.008) * fall(t, 0.34);
    (3.5 * y).sin()
}

/// An udu, the clay pot drum: a palm over the hole pumps the air inside,
/// so the sound is a resonance blown rather than struck — noise swelling in
/// over 30 ms through a narrow band at 220 Hz that bends up as the palm
/// lifts — the pot's wall, ringing at 640 Hz and 1.4 kHz, and the slap of
/// the palm arriving.
fn udu(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(640.0, 5.0, fs);
        st.band[1].set(1_400.0, 3.0, fs);
        st.band[2].set(2_000.0, 0.8, fs);
    }
    let palm = st.band[2].bp(st.noise(SLAP)) * (-t / 0.004).exp();
    let push = st.pink(AIR) * rise(t, 0.03) * fall(t, 0.28);
    let f = 205.0 + 18.0 * (1.0 - (-t / 0.04).exp());
    let hole = st.sweep[0].bandpass(push, f, 30.0, fs);
    let wall = st.band[0].bp(push) * 3.0 + st.band[1].bp(push) * 1.2;
    (hole * 0.3 + wall * 0.6 + palm * 0.4) * trim(t, 0.3, 0.06)
}

/// A tabla's right-hand drum: its loaded head rings in tune — five modes on
/// a harmonic series from 780 Hz — and the finger's strike lifts them a
/// quarter of the way up before they settle, under the sharp snap of the
/// skin.
fn tabla(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const ROOT: f64 = 780.0;
    const RING: [f64; 5] = [0.17, 0.1, 0.07, 0.05, 0.04];
    const STRIKE: f64 = 0.0006;
    if v.studio.n == 0 {
        for (k, &ring) in RING.iter().enumerate() {
            v.bank.set(k, ROOT * (k + 1) as f64, ring, unit_area(STRIKE, fs), 0.95_f64.powi(k as i32), 0.0, fs);
        }
        v.studio.band[0].set(2_000.0, 0.707, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(1.0 + 0.25 * (-t / 0.02).exp(), RING.len());
    }
    let (head, _) = v.bank.tick(pulse(t, STRIKE));
    let st = &mut v.studio;
    let snap = st.band[0].hp(st.noise(SKIN)) * (-t / 0.006).exp();
    head * 1.4 + snap * 1.5
}

/// A finger cymbal: two small bells touched together, so its modes come in
/// pairs a few hertz apart that beat — the shimmer of a ching — high above
/// 5 kHz, the brightest dying first and the lowest ringing on, from a tap
/// with no body under it and a moment of fizz.
fn ching(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MODES: [(f64, f64, f64); 5] = [
        (5_890.0, 0.14, 0.8),
        (5_255.0, 0.24, 0.5),
        (11_200.0, 0.1, 1.0),
        (13_400.0, 0.08, 0.9),
        (16_100.0, 0.06, 0.8),
    ];
    const TAP: f64 = 0.0001;
    if v.studio.n == 0 {
        for (k, &(hz, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(2 * k, hz, ring, unit_area(TAP, fs), gain, 0.0, fs);
            v.bank.set(2 * k + 1, hz * 1.0021, ring * 0.9, unit_area(TAP, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(8_000.0, 0.707, fs);
    }
    let (bells, _) = v.bank.tick(pulse(t, TAP));
    let st = &mut v.studio;
    let fizz = st.band[0].hp(st.noise(SLAP)) * (-t / 0.006).exp();
    bells * 0.6 + fizz * 0.4
}

/// A vibraslap: a wooden ball knocks a box of loose metal teeth, and they
/// chatter on in a train of strikes that come slower and fade — the loudest
/// a moment after the knock — each ringing the box at 4.6 and 3.2 kHz.
fn vibraslap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const STRIKES: [(f64, f64); 8] = [
        (0.0, 1.3),
        (0.045, 1.0),
        (0.095, 0.85),
        (0.15, 0.7),
        (0.21, 0.55),
        (0.275, 0.4),
        (0.345, 0.27),
        (0.42, 0.16),
    ];
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_600.0, 5.0, fs);
        st.band[1].set(3_200.0, 4.0, fs);
        st.band[2].set(1_500.0, 0.707, fs);
    }
    let env: f64 = STRIKES.iter().filter(|s| t >= s.0).map(|&(at, a)| a * (-(t - at) / 0.02).exp()).sum();
    let x = st.band[2].hp(st.noise(RATTLE)) * env;
    st.band[0].bp(x) + st.band[1].bp(x) * 0.7 + x * 0.15
}

/// A steel tongue drum played with a felt mallet: one pure mode a little
/// under 180 Hz that sags as the tongue settles, a faint octave above it,
/// and the mallet's soft tick on the steel.
fn tongue(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const MALLET: f64 = 0.004;
    if v.studio.n == 0 {
        v.bank.set(0, 165.0, 0.3, unit_area(MALLET, fs), 1.0, 0.0, fs);
        v.bank.set(1, 330.0 * 1.004, 0.12, unit_area(MALLET, fs), 0.06, 0.0, fs);
        v.studio.band[0].set(2_000.0, 1.2, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(1.0 + 0.1 * (-t / 0.03).exp(), 2);
    }
    let (tone, _) = v.bank.tick(pulse(t, MALLET));
    let st = &mut v.studio;
    let tick = st.band[0].bp(st.noise(SLAP)) * (-t / 0.002).exp();
    tone * 2.5 + tick * 1.2
}

/// A rain stick turned briefly: pebbles falling through a tube of pins, a
/// stream of tiny grains that pours in and thins away, each ringing a pin of
/// its own pitch somewhere between 5 and 10 kHz.
fn rain_stick(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(4_500.0, 0.707, fs);
        // s[0]: the pitch of the pin now ringing.
        st.s[0] = 7_000.0;
    }
    let density = rise(t, 0.028) * fall(t, 0.6);
    let hit = st.uniform(BEAD) < 8_000.0 * density / fs;
    if hit {
        st.s[0] = 5_000.0 + 5_000.0 * st.uniform(PITCH);
    }
    let grain = if hit { st.noise(SIZE) * density.sqrt() } else { 0.0 };
    let pin = st.sweep[0].bandpass(grain, st.s[0], 9.0, fs);
    st.band[0].hp(pin * 3.0 + grain * 0.3)
}

/// Sleigh bells: twenty small bells between 2.6 and 9 kHz, set ringing by a
/// hard first jolt — the stick striking the frame — and a shake of jingle
/// grains over the next 30 ms, and left to ring together.
fn sleigh_bells(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const BELLS: usize = 20;
    if v.studio.n == 0 {
        for k in 0..BELLS {
            // An irregular spread of pitches, as no two bells are cast alike.
            let hz = 2_600.0 * (1.0 + 2.3 * (k as f64 / BELLS as f64) + 0.03 * ((k * 7 % 5) as f64));
            v.bank.set(k, hz, 0.42 + 0.01 * (k % 4) as f64, 1.0, 1.0, 0.0, fs);
        }
    }
    let st = &mut v.studio;
    let jolt = st.noise(SLAP) * (-t / 0.0015).exp() * 0.5;
    let shake = (-t / 0.01).exp();
    let grain = st.grain(BEAD, 1_500.0, shake, fs);
    let (bells, _) = v.bank.tick(grain + jolt);
    bells * 0.25 + jolt * 0.5
}

/// A cuica, the friction drum: a wet cloth drawn along a stick inside the
/// drum, which is a stick-slip oscillator — a bright buzz — sliding from
/// 255 Hz down to 200 as the pull goes on, through the head's formants at
/// 450 Hz and 1.8 kHz, the wet cloth's roughness in it; a short catch, then
/// the long pull.
fn cuica(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(450.0, 3.0, fs);
        st.band[1].set(1_800.0, 2.0, fs);
        st.band[2].set(6_000.0, 0.707, fs);
    }
    let f = 200.0 + 55.0 * (-t / 0.12).exp();
    // Stick-slip: the cloth catches for most of a cycle and slips at once.
    let p = st.ramp(0, f, fs);
    let buzz = if p < 0.85 { p / 0.85 } else { (1.0 - p) / 0.15 } * 2.0 - 1.0 + 0.3 * st.noise(SKIN);
    let first = 0.6 * rise(t, 0.004) * fall(t, 0.2);
    let second = if t > 0.18 { rise(t - 0.18, 0.02) * fall(t - 0.18, 0.75) } else { 0.0 };
    let x = buzz * (first + second);
    let head = st.band[0].bp(x) * 0.6 + st.band[1].bp(x) * 1.6 + x * 0.8;
    st.band[2].lp(head)
}

/// A taiko: a big two-headed drum struck with a heavy stick. Seven membrane
/// modes from 52 Hz, the strike bending them up a fifth of the way, the far
/// head answering with the loudest tone of all near 250 Hz, and the stick's
/// thud on the skin.
fn taiko(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const ROOT: f64 = 52.0;
    const RING: [f64; 7] = [0.55, 0.3, 0.2, 0.18, 0.12, 0.1, 0.08];
    const STICK: f64 = 0.004;
    if v.studio.n == 0 {
        for (k, &ring) in RING.iter().enumerate() {
            let ratio = BESSEL_ZERO[k] / BESSEL_ZERO[0];
            v.bank.set(k, ROOT * ratio, ring, unit_area(STICK, fs), 1.0 / (1.0 + 0.4 * k as f64), 0.0, fs);
        }
        // The far head, tuned higher, ringing long.
        v.bank.set(7, 252.0, 0.5, unit_area(STICK, fs), 2.0, 0.0, fs);
        v.studio.band[0].set(900.0, 0.8, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(1.0 + 0.2 * (-t / 0.02).exp(), 8);
    }
    let (drum, _) = v.bank.tick(pulse(t, STICK));
    let st = &mut v.studio;
    let thud = st.band[0].bp(st.noise(SKIN)) * (-t / 0.01).exp();
    warm(drum * 1.2 * accent(t, 0.5, 0.03) + thud * 1.2, 1.3)
}
