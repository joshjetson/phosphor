//! The kicks, from C2, tightest first: a knock cut off by the sampler at
//! the bottom of the run, then short knocking kicks, thuds and soft subs,
//! round kicks off records and old samplers, and a loose boom at the top.
//!
//! The lo-fi library's largest kick character, a short round sub, is not
//! here, nor two other soft subs: measured, they are Platinum Era's kicks,
//! and the kit plays its own characters rather than another kit's twice.

use super::super::super::*;
use super::super::acoustic::RETUNE_INTERVAL;
use super::super::shapes::{fall, rise};
use super::stage::{lean, pulse, trim, unit_area, warm, Glide, Sound};
use super::wow;

#[rustfmt::skip]
pub(super) const KICKS: [Sound; 10] = [
    Sound { name: "clipped-knock", play: clipped_knock, drive: 0.43, length: 0.049 },
    Sound { name: "knock", play: knock, drive: 0.54, length: 0.087 },
    Sound { name: "dusty-sub", play: dusty_sub, drive: 1.07, length: 0.138 },
    Sound { name: "box-thud", play: box_thud, drive: 0.3, length: 0.141 },
    Sound { name: "beating", play: beating, drive: 0.71, length: 0.143 },
    Sound { name: "felt", play: felt, drive: 0.81, length: 0.162 },
    Sound { name: "boom-bap", play: boom_bap, drive: 0.87, length: 0.231 },
    Sound { name: "old-sampler", play: old_sampler, drive: 0.78, length: 0.232 },
    Sound { name: "long-sub", play: long_sub, drive: 0.68, length: 0.345 },
    Sound { name: "boom", play: boom, drive: 0.5, length: 0.419 },
];

// Each layer's own noise, by tag. A tag's number is what its noise is, so
// these numbers stay as they are whatever the names.
const BEATER: u64 = 101;
const DUST: u64 = 102;
const HISS: u64 = 103;
const SURFACE: u64 = 201;
const SNAP: u64 = 202;
const FAINT_HISS: u64 = 241;
const TAP: u64 = 242;

/// A resonant low-pass struck by a pulse and swept down the glide, so the
/// drum is the filter's own ring falling from 140 to 70 Hz, leaning into a
/// transformer's second harmonic, its octave over the first 30 ms — then cut
/// by the sampler at 50 ms, the way a knock was chopped off the record.
fn clipped_knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 66.0, fast: 110.0, fast_tau: 0.01, slow: 50.0, slow_tau: 0.04 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(350.0, 0.707, fs);
    }
    let hit = pulse(t, 0.004) * 20.0;
    let f = GLIDE.at(t);
    let (lp, _, _) = st.sweep[0].tick(hit, f, 9.0, fs);
    let octave = st.sine(0, 2.0 * f, fs) * (-t / 0.03).exp() * 0.35;
    st.band[0].lp(lean(lp * 0.08, 3.5, 0.9) + octave) * trim(t, 0.04, 0.01)
}

/// The knock itself: a sine on a fast, short glide into the low 80s,
/// wave-folded at the strike — a fold gives it a hollow, boxy front that a
/// clip would make buzzy — and chopped at 85 ms.
fn knock(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 82.0, fast: 180.0, fast_tau: 0.008, slow: 20.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(400.0, 0.707, fs);
    }
    let fold = 1.0 + 1.6 * (-t / 0.015).exp();
    let y = (st.sine(0, GLIDE.at(t), fs) * fold * rise(t, 0.001)).sin() / fold.sin();
    st.band[0].lp(y) * trim(t, 0.075, 0.012)
}

/// A deep, short sub made of its fundamental and its own octave decaying at
/// different rates — the octave gone in 20 ms, so the attack is round and
/// the body is pure — with the faint snap of the beater and the record's
/// dust left on it after.
fn dusty_sub(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 52.0, fast: 60.0, fast_tau: 0.015, slow: 18.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(1_500.0, 0.8, fs);
        st.band[1].set(7_000.0, 0.6, fs);
    }
    let f = GLIDE.at(t);
    let amp = rise(t, 0.002) * (0.06 + 0.94 * (-t / 0.0045).exp()) * if t < 0.09 { 1.0 } else { fall(t - 0.09, 0.09) };
    let body = st.sine(0, f, fs) * amp + st.sine(1, 2.0 * f, fs) * 0.35 * (-t / 0.02).exp();
    let snap = st.band[0].bp(st.noise(SNAP)) * (-t / 0.003).exp();
    let dust = st.band[1].bp(st.grain(SURFACE, 90.0, 1.0, fs)) * fall(t, 0.2);
    lean(body, 1.4, 0.2) + snap * 0.08 + dust * 0.1
}

/// A thud more than a kick, as if a box were struck: a square wave held at
/// 128 Hz through a low-pass at 300 Hz, so its odd harmonics round into a
/// hollow tone, the box's own 100 Hz under it and the knuckle's tap on it,
/// cut where the sample ends.
fn box_thud(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(300.0, 0.707, fs);
        st.band[1].set(300.0, 0.707, fs);
        st.band[2].set(1_000.0, 0.707, fs);
    }
    let square = if st.ramp(0, 128.0 * (1.0 + 0.05 * (-t / 0.01).exp()), fs) < 0.5 { 1.0 } else { -1.0 };
    let amp = rise(t, 0.001) * (0.7 + 0.3 * (-t / 0.02).exp()) * if t < 0.1 { 1.0 } else { fall(t - 0.1, 0.05) };
    let once = st.band[0].lp(square * amp);
    let under = st.sine(1, 100.0, fs) * amp;
    let knock = st.band[2].hp(st.noise(TAP)) * (-t / 0.002).exp();
    (st.band[1].lp(once) * 1.6 + under + knock * 0.3) * trim(t, 0.13, 0.02)
}

/// Two sines a few hertz apart near 77 Hz, so the kick swells and thins as
/// they beat against each other, after a quick drop from the strike, over a
/// third sine a fourth below — and the faint hiss of the tape it was
/// bounced to, lifting with it.
fn beating(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 76.0, fast: 140.0, fast_tau: 0.006, slow: 10.0, slow_tau: 0.05 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(5_000.0, 0.7, fs);
    }
    let f = GLIDE.at(t);
    let amp = rise(t, 0.001) * if t < 0.045 { 1.0 } else { fall(t - 0.045, 0.1) };
    let pair = (st.sine(0, f, fs) + st.sine(1, f * 1.055, fs)) * 0.5 * amp + st.sine(2, f * 0.72, fs) * 0.45 * amp;
    let hiss = st.band[0].bp(st.noise(FAINT_HISS)) * rise(t, 0.015) * fall(t, 0.08);
    warm(pair, 1.3) + hiss * 0.012
}

/// A slack membrane struck by a felt beater: three modes at a loose head's
/// ratios, all bent down the glide as the head relaxes, and the felt's soft
/// thud through a low-pass, so the attack is a push rather than a click.
fn felt(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 38.0, fast: 150.0, fast_tau: 0.008, slow: 100.0, slow_tau: 0.04 };
    const MODES: [(f64, f64, f64); 3] = [(1.0, 0.13, 1.0), (1.52, 0.04, 0.12), (2.1, 0.03, 0.1)];
    const FELT: f64 = 0.004;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(FELT, fs), gain, 0.0, fs);
        }
        v.studio.band[0].set(2_500.0, 0.707, fs);
        v.studio.band[1].set(900.0, 0.707, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, MODES.len());
    }
    let beater = pulse(t, FELT);
    let (head, _) = v.bank.tick(beater);
    let st = &mut v.studio;
    let thud = st.band[0].lp(st.noise(BEATER) * (-t / 0.003).exp());
    let x = head * 1.6 + thud * 4.0;
    st.band[1].lp(warm(x, 1.4)) * trim(t, 0.13, 0.04)
}

/// A boom bap kick as it was made: a two-operator FM kick whose index falls
/// in 25 ms to a trace, so its front is bright and its body a sine with a
/// little edge left on it, on a long glide into the high 40s — and on top,
/// the surface of the record it was sampled from, hissing with it for 60 ms.
fn boom_bap(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 48.0, fast: 90.0, fast_tau: 0.009, slow: 50.0, slow_tau: 0.1 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.5, fs);
        st.band[1].set(9_000.0, 0.707, fs);
    }
    let f = GLIDE.at(t);
    let index = 0.3 + 1.9 * (-t / 0.025).exp();
    let modulator = st.sine(1, f, fs) * index;
    let p = st.ramp(0, f, fs);
    let amp = rise(t, 0.001) * (0.45 + 0.55 * (-t / 0.015).exp()) * if t < 0.15 { 1.0 } else { fall(t - 0.15, 0.1) };
    let body = (std::f64::consts::TAU * p + modulator).sin() * amp;
    let hiss = st.band[0].hp(st.noise(SURFACE)) * (-t / 0.03).exp();
    let surface = st.band[1].lp(hiss);
    body + surface * 0.3
}

/// A round kick played back from an old sampler: a sine on a long glide
/// into the 40s, read out at 26 kHz and twelve bits — the held words and the
/// coarse steps are the grain on it — with the surface hiss of the record
/// it was sampled from on the first 70 ms.
fn old_sampler(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 46.0, fast: 150.0, fast_tau: 0.006, slow: 70.0, slow_tau: 0.07 };
    const RATE: f64 = 26_040.0;
    const STEPS: f64 = 2_048.0;
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(2_500.0, 0.5, fs);
        // s[0]: the converter's clock; s[1]: the word it holds.
        st.s[0] = 1.0;
    }
    let amp = rise(t, 0.001) * (0.4 + 0.6 * (-t / 0.015).exp()) * if t < 0.15 { 1.0 } else { fall(t - 0.15, 0.1) };
    let y = st.sine(0, GLIDE.at(t), fs) * amp;
    st.s[0] += RATE / fs;
    if st.s[0] >= 1.0 {
        st.s[0] -= 1.0;
        st.s[1] = (y * STEPS).round() / STEPS;
    }
    let hiss = st.band[0].hp(st.noise(FAINT_HISS)) * (-t / 0.035).exp();
    st.s[1] + hiss * 0.08
}

/// A triangle on a long glide into the sub, its octave over the first
/// 60 ms, rounded to a near-sine by a low-pass that keeps its third harmonic
/// and leaning into the tape, with a slow wow through it — a kick off a
/// worn cassette — and the dust of the record it came from crackling in
/// its tail.
fn long_sub(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 36.0, fast: 160.0, fast_tau: 0.008, slow: 60.0, slow_tau: 0.06 };
    let st = &mut v.studio;
    if st.n == 0 {
        st.band[0].set(240.0, 0.707, fs);
        st.band[1].set(5_000.0, 0.8, fs);
        st.band[2].set(1_200.0, 0.707, fs);
    }
    let f = GLIDE.at(t) * wow(t, 0.012, 0.9, 0.6);
    let p = st.ramp(0, f, fs);
    let tri = 4.0 * (p - 0.5).abs() - 1.0;
    // A quick first drop and a long, low tail: the sub hangs on after the
    // hit has gone.
    let tail = 0.75 * fall(t, 0.1) + 0.25 * fall(t, 0.5);
    let amp = rise(t, 0.002) * (0.3 + 0.7 * (-t / 0.02).exp()) * tail;
    let second = st.sine(1, 2.0 * f, fs) * amp * 0.8 * (-t / 0.06).exp();
    let body = lean(st.band[0].lp(tri * amp + second) * 1.6, 2.0, 0.5);
    let tick = st.band[2].hp(st.noise(BEATER)) * (-t / 0.0012).exp();
    let dust = st.band[1].bp(st.grain(DUST, 120.0, 1.0, fs)) * fall(t, 0.3);
    warm(body, 1.2) + tick * 0.04 + dust * 0.3
}

/// A loose, boomy drum more than a kick: two coupled modes near 100 and
/// 145 Hz ringing a quarter second from a soft mallet, a little bend as the
/// head settles, the mallet's knock on top, the floor's 50 Hz under it, and
/// the tape's hiss lifting with it and fading after.
fn boom(v: &mut DrumVoice, t: f64, fs: f64) -> f64 {
    const GLIDE: Glide = Glide { end: 97.0, fast: 70.0, fast_tau: 0.012, slow: 12.0, slow_tau: 0.08 };
    const MODES: [(f64, f64, f64); 3] = [(1.0, 0.2, 1.0), (1.48, 0.18, 1.1), (2.3, 0.05, 0.3)];
    const MALLET: f64 = 0.005;
    if v.studio.n == 0 {
        for (k, &(ratio, ring, gain)) in MODES.iter().enumerate() {
            v.bank.set(k, GLIDE.end * ratio, ring, unit_area(MALLET, fs), gain, 0.0, fs);
        }
        v.bank.couple(1, 0.2);
        v.studio.band[0].set(900.0, 0.707, fs);
        v.studio.band[1].set(6_000.0, 0.5, fs);
        v.studio.band[2].set(1_800.0, 0.8, fs);
    }
    if v.studio.n.is_multiple_of(RETUNE_INTERVAL) {
        v.bank.retune(GLIDE.at(t) / GLIDE.end, 2);
    }
    let (head, _) = v.bank.tick(pulse(t, MALLET));
    let st = &mut v.studio;
    let knock = st.band[2].bp(st.noise(BEATER)) * (-t / 0.004).exp();
    let hiss = st.band[1].bp(st.noise(HISS)) * rise(t, 0.01) * fall(t, 0.4);
    let sub = st.sine(0, 50.0, fs) * rise(t, 0.01) * fall(t, 0.3);
    st.band[0].lp(warm(head * 1.5, 1.3)) + knock * 0.12 + sub * 0.6 + hiss * 0.004
}
