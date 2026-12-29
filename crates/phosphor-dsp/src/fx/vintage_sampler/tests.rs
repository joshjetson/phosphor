//! The vintage sampler held to the study it was built from: the plugin's
//! measured response where the plugin is right, and the clean reference
//! model where the plugin is not.

use super::*;
use std::f64::consts::TAU;

const FS: f64 = 48_000.0;
const BLOCK: usize = 512;

// ── Rigs ──

/// A sampler at `fs` with the hiss off, so a measurement sees the converter
/// and nothing else, and `settings` on top.
///
/// Made at 48 kHz and moved to `fs`, the way the mixer does it — built at a
/// design rate, then `init` at the device's — so every measurement here is
/// of that path.
pub(super) fn quiet(fs: f64, settings: &[(usize, f32)]) -> VintageSampler {
    let mut s = VintageSampler::new(48_000.0);
    s.set_sample_rate(fs);
    s.set_param_natural(PARAM_HISS_DBFS, HISS_OFF_DBFS);
    for &(index, value) in settings {
        s.set_param_natural(index, value);
    }
    s.snap();
    s
}

/// The same signal on both inputs; the left output back.
fn render_with(s: &mut VintageSampler, input: &[f32], block: usize) -> Vec<f32> {
    let mut left = input.to_vec();
    let mut right = input.to_vec();
    for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        s.process(l, r);
    }
    left
}

pub(super) fn render(s: &mut VintageSampler, input: &[f32]) -> Vec<f32> {
    render_with(s, input, BLOCK)
}

fn sine(hz: f64, amplitude: f64, frames: usize, fs: f64) -> Vec<f32> {
    (0..frames).map(|i| (amplitude * (TAU * hz * i as f64 / fs).sin()) as f32).collect()
}

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-30).log10()
}

/// The amplitude of the component at `hz`, by projection onto a sine and a
/// cosine over a whole number of its cycles.
fn amplitude_at(x: &[f32], hz: f64, fs: f64) -> f64 {
    let cycles = ((x.len() as f64 * hz / fs).floor()).max(1.0);
    let n = ((cycles * fs / hz).round() as usize).min(x.len());
    let (mut s, mut c) = (0.0, 0.0);
    for (i, &v) in x[..n].iter().enumerate() {
        let phase = TAU * hz * i as f64 / fs;
        s += f64::from(v) * phase.sin();
        c += f64::from(v) * phase.cos();
    }
    2.0 * (s * s + c * c).sqrt() / n as f64
}

/// Steady-state gain at `hz`, in decibels, for a −12 dBFS sine.
fn gain_db(fs: f64, settings: &[(usize, f32)], hz: f64) -> f64 {
    let mut s = quiet(fs, settings);
    let frames = (0.35 * fs) as usize;
    let out = render(&mut s, &sine(hz, 0.25, frames, fs));
    db(amplitude_at(&out[frames / 3..], hz, fs) / 0.25)
}

/// Where the response first falls 3 dB below its level at 200 Hz, by
/// bisection between `low` and `high`.
fn minus3_hz(fs: f64, settings: &[(usize, f32)], low: f64, high: f64) -> f64 {
    let reference = gain_db(fs, settings, 200.0);
    let (mut lo, mut hi) = (low, high);
    for _ in 0..14 {
        let mid = (lo * hi).sqrt();
        if gain_db(fs, settings, mid) - reference > -3.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo * hi).sqrt()
}

/// An in-place radix-2 FFT.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (wr, wi) = ((-TAU / len as f64).cos(), (-TAU / len as f64).sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// The power spectrum of a Blackman-Harris-windowed block, `n` a power of
/// two. The window keeps a tone's skirt 92 dB down a few bins out, so what
/// is left between the lines is the signal's and not the window's.
fn power_spectrum(x: &[f32]) -> Vec<f64> {
    let n = x.len();
    let mut re: Vec<f64> = x
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let p = TAU * i as f64 / n as f64;
            let w = 0.358_75 - 0.488_29 * p.cos() + 0.141_28 * (2.0 * p).cos() - 0.011_68 * (3.0 * p).cos();
            f64::from(v) * w
        })
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    (0..n / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect()
}

/// Everything in 20 Hz–20 kHz that is neither the tone, nor one of its
/// harmonics, nor one of the machine's own lines — a harmonic mirrored
/// about a multiple of its clock, which is what a real converter makes —
/// relative to the tone: `(sum, largest single line)`, in dBc.
///
/// What is left is exactly what the plugin got wrong: lines that belong to
/// the host's grid and not to the machine.
fn stray_dbc(out: &[f32], f0: f64, clock: f64, fs: f64) -> (f64, f64) {
    let power = power_spectrum(out);
    let bin_hz = fs / (2 * power.len()) as f64;
    let mut own = vec![false; power.len()];
    let mut mark = |hz: f64| {
        let centre = hz / bin_hz;
        let reach = 12.0 / bin_hz;
        let from = (centre - reach).max(0.0) as usize;
        if from >= power.len() {
            return;
        }
        let to = ((centre + reach) as usize).min(power.len() - 1);
        own[from..=to].iter_mut().for_each(|b| *b = true);
    };
    for h in 1..80 {
        mark(h as f64 * f0);
        for k in 1..12 {
            mark((k as f64 * clock - h as f64 * f0).abs());
            mark(k as f64 * clock + h as f64 * f0);
        }
    }
    for k in 1..12 {
        mark(k as f64 * clock);
    }
    let tone: f64 = (0..power.len())
        .filter(|&k| (k as f64 * bin_hz - f0).abs() < 12.0)
        .map(|k| power[k])
        .sum();
    let (mut sum, mut worst) = (0.0, 0.0f64);
    for (k, &p) in power.iter().enumerate() {
        let hz = k as f64 * bin_hz;
        if (20.0..20_000.0).contains(&hz) && !own[k] {
            sum += p;
            worst = worst.max(p);
        }
    }
    (10.0 * (sum / tone).log10(), 10.0 * (worst / tone).log10())
}

// ── The fault this was built to not have ──

/// **No stray tones, at any bandwidth, at 48 or 192 kHz.**
///
/// The plugin's 5 kHz tone came back with non-harmonic lines at −30 dBc at
/// the factory setting and −21 dBc at its worst, and different ones at every
/// host rate. Here, with the machine's own lines set aside, what is left of
/// a −12 dBFS tone is the twelve-bit word's own noise — −62 to −64 dBc,
/// which is what twelve bits are — and no single line rises above −80 dBc.
#[test]
fn no_stray_tones_at_any_bandwidth_or_host_rate() {
    for fs in [48_000.0, 192_000.0] {
        let n = if fs > 96_000.0 { 1 << 17 } else { 1 << 15 };
        for bw in [3_000.0f32, 5_000.0, 7_500.0, 10_000.0, 15_000.0, 19_200.0] {
            for f0 in [997.0, 1_993.7, 4_987.0, 9_973.0] {
                if f0 > 0.9 * f64::from(bw) {
                    continue;
                }
                let mut s = quiet(fs, &[(PARAM_BANDWIDTH_HZ, bw)]);
                let skip = (0.3 * fs) as usize;
                let out = render(&mut s, &sine(f0, 0.25, skip + n, fs));
                let (sum, worst) = stray_dbc(&out[skip..], f0, clock_hz(f64::from(bw)), fs);
                assert!(sum <= -60.0, "{fs} Hz, bw {bw}, {f0} Hz: stray content {sum:.1} dBc");
                assert!(worst <= -80.0, "{fs} Hz, bw {bw}, {f0} Hz: a stray line at {worst:.1} dBc");
            }
        }
    }
}

/// **The response does not move with the host rate.** The −3 dB point of
/// every bandwidth agrees within 3% from 44.1 to 192 kHz; the plugin's moved
/// by up to 6% between 48 and 96 alone.
#[test]
fn the_host_rate_does_not_change_the_sound() {
    for bw in [3_000.0f32, 10_000.0, 19_200.0] {
        let at = |fs: f64| minus3_hz(fs, &[(PARAM_BANDWIDTH_HZ, bw)], 1_000.0, 21_000.0);
        let reference = at(48_000.0);
        for fs in [44_100.0, 96_000.0, 192_000.0] {
            let here = at(fs);
            assert!(
                (here / reference - 1.0).abs() < 0.03,
                "bw {bw}: −3 dB at {here:.0} Hz at {fs}, {reference:.0} Hz at 48 kHz"
            );
        }
    }
}

// ── The response, against the measurements ──

/// **The bandwidth's corners: the clean reference, and near the plugin.**
///
/// Two 6-pole Butterworths at the bandwidth and the hold's own sin(x)/x
/// droop put −3 dB at 0.86 of the bandwidth at every setting, within 2% of
/// the study's offline reference chain. The plugin's corner climbs from
/// 0.77 to 1.02 of it as the bandwidth rises — a treble lift its host-grid
/// hold adds, which moves with the host rate — so against the plugin the
/// tolerance is 12% and the top setting, where the plugin's clock lands on
/// a 48 kHz host's and its response jumps 7 dB at 15 kHz, is the reference
/// model's alone.
#[test]
fn the_bandwidth_corners_match_the_measurements() {
    // (bandwidth, the reference chain's −3 dB, the plugin's at 48 kHz)
    let table = [
        (3_000.0f32, 2_569.0, Some(2_314.0)),
        (4_000.0, 3_428.0, Some(3_173.0)),
        (5_000.0, 4_283.0, Some(4_093.0)),
        (7_500.0, 6_431.0, Some(6_636.0)),
        (10_000.0, 8_590.0, Some(9_281.0)),
        (12_500.0, 10_740.0, Some(11_977.0)),
        (15_000.0, 12_926.0, Some(14_552.0)),
        (17_500.0, 15_111.0, Some(17_054.0)),
        (19_200.0, 16_638.0, None),
    ];
    for (bw, reference, plugin) in table {
        let corner = minus3_hz(FS, &[(PARAM_BANDWIDTH_HZ, bw)], 1_000.0, 21_000.0);
        assert!(
            (corner / reference - 1.0).abs() < 0.02,
            "bw {bw}: −3 dB at {corner:.0} Hz, the reference chain's at {reference:.0}"
        );
        if let Some(plugin) = plugin {
            assert!(
                (corner / plugin - 1.0).abs() < 0.12,
                "bw {bw}: −3 dB at {corner:.0} Hz, the plugin's at {plugin:.0}"
            );
        }
    }
}

/// **The filter knob follows the measured curve** — a 341 Hz floor, an
/// octave every 7.8 steps above it — within 4% from 0 to 70, measured at the
/// widest bandwidth so the knob is the only thing in the way.
#[test]
fn the_filter_knob_follows_the_measured_curve() {
    let measured = [
        (0.0f32, 340.0),
        (10.0, 343.0),
        (20.0, 366.0),
        (25.0, 416.0),
        (30.0, 521.0),
        (35.0, 732.0),
        (40.0, 1_104.0),
        (45.0, 1_720.0),
        (50.0, 2_698.0),
        (55.0, 4_207.0),
        (60.0, 6_495.0),
        (65.0, 9_820.0),
        (70.0, 14_121.0),
    ];
    for (knob, hz) in measured {
        let corner = minus3_hz(
            FS,
            &[(PARAM_BANDWIDTH_HZ, 19_200.0), (PARAM_FILTER, knob)],
            100.0,
            21_000.0,
        );
        assert!((corner / hz - 1.0).abs() < 0.04, "filter {knob}: −3 dB at {corner:.0} Hz, measured {hz:.0}");
    }
    // Open well before the top: past the bandwidth by a quarter, the knob
    // has nothing left to take.
    assert!(filter_is_open(78.0, 19_200.0));
    assert!(!filter_is_open(60.0, 10_000.0));
}

/// **Brilliance is the measured tilt**: ±50 within 1 dB of the plugin's
/// curve from 2 to 16 kHz, and exactly flat at 0.
#[test]
fn brilliance_is_the_measured_tilt() {
    let bw = (PARAM_BANDWIDTH_HZ, 19_200.0);
    // (Hz, measured at +50, measured at −50), each against brilliance 0.
    let measured = [
        (2_000.0, 0.37, -0.25),
        (5_000.0, 1.91, -1.48),
        (8_000.0, 3.83, -3.40),
        (10_000.0, 5.08, -4.86),
        (12_000.0, 6.30, -6.38),
        (16_000.0, 8.71, -9.19),
    ];
    for (hz, up, down) in measured {
        let flat = gain_db(FS, &[bw], hz);
        let lifted = gain_db(FS, &[bw, (PARAM_BRILLIANCE, 50.0)], hz) - flat;
        let cut = gain_db(FS, &[bw, (PARAM_BRILLIANCE, -50.0)], hz) - flat;
        assert!((lifted - up).abs() < 1.0, "+50 at {hz} Hz: {lifted:+.2} dB, measured {up:+.2}");
        assert!((cut - down).abs() < 1.0, "−50 at {hz} Hz: {cut:+.2} dB, measured {down:+.2}");
        // The panel's closed form is the shelf that runs.
        assert!((brilliance_db(50.0, hz) - lifted).abs() < 0.3, "readout at {hz} Hz");
    }
}

/// **The low cut is the measured coupling**, within 0.3 dB from 10 to
/// 100 Hz.
#[test]
fn the_low_cut_is_the_measured_coupling() {
    let measured = [(10.0, -11.14), (15.0, -6.14), (20.0, -3.64), (30.0, -1.60), (60.0, -0.38), (100.0, -0.13)];
    for (hz, expected) in measured {
        let mut s = quiet(FS, &[]);
        let frames = (2.5 * FS) as usize;
        let out = render(&mut s, &sine(hz, 0.25, frames, FS));
        let gain = db(amplitude_at(&out[frames / 2..], hz, FS) / 0.25);
        assert!((gain - expected).abs() < 0.3, "{hz} Hz: {gain:+.2} dB, measured {expected:+.2}");
    }
}

// ── The word ──

/// **Twelve bits of grain.** A −40 dBFS tone comes back with everything
/// that is not the tone at −37 dBc, the twelve-bit floor, where the plugin
/// measured −36.8; the harmonic share of it, averaged over a few dB either
/// side because an undithered word's harmonics swing with the exact level,
/// sits in the span the plugin's did (−38 to −55 dB).
#[test]
fn twelve_bits_of_grain() {
    let f0 = 101.3;
    let frames = (1.2 * FS) as usize;
    let mut harmonic_power = 0.0;
    let mut count = 0.0;
    for step in 0..13 {
        let level = -43.0 + 0.5 * f64::from(step);
        let mut s = quiet(FS, &[]);
        let out = render(&mut s, &sine(f0, 10f64.powf(level / 20.0), frames, FS));
        let tail = &out[frames - (1 << 15)..];
        let power = power_spectrum(tail);
        let bin_hz = FS / (2 * power.len()) as f64;
        let band = |hz: f64| -> f64 {
            (0..power.len()).filter(|&k| (k as f64 * bin_hz - hz).abs() < 12.0).map(|k| power[k]).sum()
        };
        let tone = band(f0);
        let harmonics: f64 = (2..10).map(|h| band(h as f64 * f0)).sum();
        harmonic_power += harmonics / tone;
        count += 1.0;
        if step == 6 {
            let all: f64 = (0..power.len())
                .filter(|&k| (20.0..20_000.0).contains(&(k as f64 * bin_hz)))
                .map(|k| power[k])
                .sum();
            let rest = 10.0 * ((all - tone) / tone).log10();
            assert!((-40.0..=-34.0).contains(&rest), "−40 dBFS: the word's floor at {rest:.1} dBc");
        }
    }
    let thd = 10.0 * (harmonic_power / count).log10();
    assert!((-56.0..=-40.0).contains(&thd), "the harmonics of the word at {thd:.1} dB");
}

/// **A tail fades into hiss, and silence is silence.**
///
/// With the hiss off a fading tone is cut to digital zero below the word's
/// last step — the fault the hiss is there for. With it on, the stretch where
/// the tone is under half a step still carries the hiss, between −95 and
/// −80 dBFS. And a second and a quarter after the input falls silent the
/// output is exactly zero again, so an idle track sleeps and an export ends.
#[test]
fn tails_fade_into_hiss_and_silence_is_silence() {
    let frames = (6.0 * FS) as usize;
    let tail: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            (0.025 * (TAU * 440.0 * t).sin() * (-2.0 * t).exp()) as f32
        })
        .collect();
    let rms = |x: &[f32]| (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    // 2.5–3 s: the tone is at −80 dBFS, well under half a step.
    let late = |out: &[f32]| rms(&out[(2.5 * FS) as usize..(3.0 * FS) as usize]);

    let mut off = quiet(FS, &[]);
    let dead = render(&mut off, &tail);
    assert_eq!(late(&dead), 0.0, "with the hiss off the tail is cut to zero");

    let mut on = VintageSampler::new(FS);
    let faded = render(&mut on, &tail);
    let level = db(late(&faded));
    assert!((-95.0..=-80.0).contains(&level), "the tail fades into hiss at {level:.1} dBFS");

    // A short burst, then silence: hiss for the hold, then exact zero.
    let mut on = VintageSampler::new(FS);
    let mut burst = sine(440.0, 0.1, (3.0 * FS) as usize, FS);
    burst[(0.1 * FS) as usize..].fill(0.0);
    let out = render(&mut on, &burst);
    let hissing = rms(&out[(0.4 * FS) as usize..(0.9 * FS) as usize]);
    assert!(hissing > 0.0, "the hiss holds on after the music");
    let after = (0.1 + HISS_HOLD_SECONDS + HISS_FADE_SECONDS + 0.1) * FS;
    assert!(out[after as usize..].iter().all(|&v| v == 0.0), "silence in is not silence out");
}

// ── The controls ──

/// **No click when any control jumps.** A −12 dBFS 220 Hz tone, every
/// control thrown to an extreme at once, and the energy above 14 kHz — where
/// a click lives and the tone has none — measured in 2.7 ms windows: around
/// the jump it rises no more than 10 dB over the louder of the settled
/// before and after.
#[test]
fn no_click_when_a_control_jumps() {
    let jumps: [(usize, f32); 10] = [
        (PARAM_INPUT_DB, 20.0),
        (PARAM_INPUT_DB, -24.0),
        (PARAM_BANDWIDTH_HZ, 3_000.0),
        (PARAM_BANDWIDTH_HZ, 19_200.0),
        (PARAM_FILTER, 0.0),
        (PARAM_BRILLIANCE, 50.0),
        (PARAM_HISS_DBFS, -50.0),
        (PARAM_MONO, 1.0),
        (PARAM_OUTPUT_DB, -24.0),
        (PARAM_MIX, 0.0),
    ];
    let frames = 2 * FS as usize;
    let at = FS as usize;
    let tone = sine(220.0, 0.25, frames, FS);
    let high = crate::filter::SvfCoeffs::new(14_000.0, 0.541, FS);
    let high2 = crate::filter::SvfCoeffs::new(14_000.0, 1.307, FS);
    for (index, value) in jumps {
        let mut s = VintageSampler::new(FS);
        let mut left = tone.clone();
        let mut right: Vec<f32> = tone.iter().map(|v| -v * 0.5).collect();
        for start in (0..frames).step_by(BLOCK) {
            if start == at {
                s.set_param_natural(index, value);
            }
            let end = (start + BLOCK).min(frames);
            s.process(&mut left[start..end], &mut right[start..end]);
        }
        // Four poles of high-pass at 14 kHz, twice.
        let mut f = [crate::filter::Svf::new(); 4];
        let hf: Vec<f64> = left
            .iter()
            .map(|&v| {
                let a = f[0].tick_with(f64::from(v), high).2;
                let b = f[1].tick_with(a, high2).2;
                let c = f[2].tick_with(b, high).2;
                f[3].tick_with(c, high2).2
            })
            .collect();
        let window = 128;
        let loudest = |from: usize, to: usize| {
            (from..to - window)
                .step_by(window / 2)
                .map(|i| (hf[i..i + window].iter().map(|v| v * v).sum::<f64>() / window as f64).sqrt())
                .fold(0.0f64, f64::max)
        };
        let before = loudest(at / 3, at - 1_000);
        let around = loudest(at - 200, at + 4_000);
        let after = loudest(at + 20_000, frames - 1_000);
        let excess = db(around) - db(before.max(after));
        assert!(excess <= 10.0, "control {index} → {value}: {excess:+.1} dB above 14 kHz at the jump");
    }
}

/// **Every block size is the same render**, bit for bit, hiss and all.
#[test]
fn every_block_size_is_the_same_render() {
    let frames = (1.5 * FS) as usize;
    let input: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            let env = if t < 0.6 { 1.0 } else { (-(t - 0.6) * 12.0).exp() };
            (env * (0.6 * (TAU * 110.0 * t).sin() + 0.3 * (TAU * 5_300.0 * t).sin())) as f32
        })
        .collect();
    let settings = [(PARAM_INPUT_DB, 9.0f32), (PARAM_BANDWIDTH_HZ, 7_300.0), (PARAM_BRILLIANCE, 30.0)];
    let make = || {
        let mut s = VintageSampler::new(FS);
        for (index, value) in settings {
            s.set_param_natural(index, value);
        }
        s.snap();
        s
    };
    let reference = render_with(&mut make(), &input, 512);
    for block in [1, 37, 64, 4_096] {
        let out = render_with(&mut make(), &input, block);
        assert!(
            reference.iter().zip(&out).all(|(a, b)| a.to_bits() == b.to_bits()),
            "block {block} rendered differently"
        );
    }
}

/// **A sampler moved to a new rate is one made there**, bit for bit: the
/// mixer builds every effect at a design rate and then moves it to the
/// device's, and a design cached for the old rate would keep its clock and
/// its corners.
#[test]
fn a_sampler_moved_to_a_rate_is_one_made_at_it() {
    for fs in [44_100.0, 96_000.0] {
        let input: Vec<f32> = (0..(0.5 * fs) as usize)
            .map(|i| (0.5 * (TAU * 220.0 * i as f64 / fs).sin() + 0.2 * (TAU * 7_100.0 * i as f64 / fs).sin()) as f32)
            .collect();
        let mut made = VintageSampler::new(fs);
        let mut moved = VintageSampler::new(48_000.0);
        moved.set_sample_rate(fs);
        let a = render(&mut made, &input);
        let b = render(&mut moved, &input);
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()), "{fs} Hz: the moved sampler differs");
    }
}

/// **A NaN does not silence it for good.** One bad sample poisons every
/// filter memory; the path notices and starts again within a flush.
#[test]
fn a_nan_is_forgotten() {
    let mut s = quiet(FS, &[]);
    let mut input = sine(440.0, 0.3, 8_192, FS);
    input[100] = f32::NAN;
    let out = render(&mut s, &input);
    assert!(out[4_096..].iter().all(|v| v.is_finite()), "the NaN stayed");
    assert!(amplitude_at(&out[6_000..], 440.0, FS) > 0.2, "the tone did not come back");
}

/// **A half mix is flat.** The dry side takes the wet path's timing — its
/// oversampler, the two 6-pole filters' phase as an all-pass, the
/// converter's kernels and half a clock period — so at 50% a swept tone
/// stays within ±1.5 dB of its own level from 100 Hz to 0.8 of the
/// bandwidth, at every bandwidth and rate. (Before, the bare dry against
/// the wet notched 12 dB at 3 kHz at the factory setting.) What is left is
/// the wet's own droop near the top of the band, about a decibel.
#[test]
fn a_half_mix_is_flat_at_every_bandwidth_and_rate() {
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        for bw in [3_000.0f32, 7_500.0, 10_000.0, 15_000.0, 19_200.0] {
            let settings = [(PARAM_BANDWIDTH_HZ, bw), (PARAM_MIX, 50.0)];
            let top = 0.8 * f64::from(bw);
            for step in 0..=12 {
                let hz = 100.0 * (top / 100.0).powf(f64::from(step) / 12.0);
                let level = gain_db(fs, &settings, hz);
                assert!(level.abs() <= 1.5, "{fs} Hz, bw {bw}: a half mix at {hz:.0} Hz is {level:+.2} dB");
            }
        }
    }
}

/// **Mix at zero is the dry side alone**: the input at its own level,
/// timed like the wet — delayed and phase-shifted, so not the input bit for
/// bit — and the same dry at every mix, so moving off zero does not jump;
/// mono is the sum on both sides.
#[test]
fn mix_zero_is_the_input_and_mono_is_the_sum() {
    let frames = 4_800;
    let left_in = sine(440.0, 0.3, frames, FS);
    let right_in = sine(660.0, 0.3, frames, FS);

    let mut s = quiet(FS, &[(PARAM_MIX, 0.0)]);
    let (mut l, mut r) = (left_in.clone(), right_in.clone());
    s.process(&mut l, &mut r);
    let tail = frames / 2..;
    assert!(db(amplitude_at(&l[tail.clone()], 440.0, FS) / 0.3).abs() < 0.05, "the dry moved in level");
    assert!(db(amplitude_at(&r[tail.clone()], 660.0, FS) / 0.3).abs() < 0.05, "the dry moved in level");
    assert!(amplitude_at(&l[tail.clone()], 660.0, FS) < 1e-4, "the dry picked up the other side");

    let mut s = quiet(FS, &[(PARAM_MONO, 1.0)]);
    let (mut l, mut r) = (left_in.clone(), right_in.clone());
    s.process(&mut l, &mut r);
    assert!(l.iter().zip(&r).all(|(a, b)| a == b), "mono is one machine on both sides");
    let a440 = amplitude_at(&l[tail.clone()], 440.0, FS);
    let a660 = amplitude_at(&l[tail], 660.0, FS);
    assert!((db(a440 / 0.15)).abs() < 0.5 && (db(a660 / 0.15)).abs() < 0.5, "mono is the sum");
}

/// **Nothing is allocated while it runs**, with every control moving.
#[test]
fn nothing_is_allocated_while_it_runs() {
    let mut s = VintageSampler::new(FS);
    let mut left = sine(220.0, 0.5, BLOCK, FS);
    let mut right = left.clone();
    s.process(&mut left, &mut right);
    let allocations = crate::synth::tests::allocations_during(|| {
        for block in 0..200 {
            let index = block % PARAM_COUNT;
            let info = natural_param(index).expect("a control");
            let t = (block as f32 * 0.37).fract();
            s.set_param_natural(index, info.min + (info.max - info.min) * t);
            s.process(&mut left, &mut right);
        }
        s.reset();
        s.snap();
    });
    assert_eq!(allocations, 0, "the audio path allocated");
}

/// **Every control round-trips** through its natural value, and nonsense
/// is clamped or refused rather than stored.
#[test]
fn every_control_round_trips_and_nonsense_is_refused() {
    let mut s = VintageSampler::new(FS);
    for index in 0..PARAM_COUNT {
        let info = natural_param(index).expect("a control");
        assert_eq!(s.param_natural(index), info.default);
        let mid = 0.5 * (info.min + info.max);
        s.set_param_natural(index, mid);
        assert_eq!(s.param_natural(index), mid);
        s.set_param_natural(index, f32::NAN);
        assert_eq!(s.param_natural(index), mid, "NaN was stored");
        s.set_param_natural(index, 1.0e9);
        assert_eq!(s.param_natural(index), info.max);
    }
    assert!(natural_param(PARAM_COUNT).is_none());
    assert_eq!(hiss_dbfs(HISS_OFF_DBFS), None);
    assert_eq!(hiss_dbfs(-80.0), Some(-80.0));
    assert_eq!(clock_hz(10_000.0), 25_000.0);
}

/// **Knob torture stays bounded**: every control thrown about every block
/// on loud noise, at two rates, and the output never leaves a sane range.
#[test]
fn knob_torture_stays_bounded() {
    for fs in [44_100.0, 96_000.0] {
        let mut s = VintageSampler::new(fs);
        let mut seed = 0x1234_5678_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..400 {
            for index in 0..PARAM_COUNT {
                if next() < 0.3 {
                    let info = natural_param(index).expect("a control");
                    s.set_param_natural(index, info.min + (info.max - info.min) * next() as f32);
                }
            }
            let mut left: Vec<f32> = (0..256).map(|_| (4.0 * (next() - 0.5)) as f32).collect();
            let mut right = left.clone();
            s.process(&mut left, &mut right);
            for v in left.iter().chain(&right) {
                assert!(v.is_finite() && v.abs() < 8.0, "{fs} Hz: {v}");
            }
        }
    }
}

/// **The picture's curve is the sound's.** The closed-form response the
/// chain list draws lands on the processor's measured one across the band,
/// at the factory settings and with the filter, the brilliance, the
/// bandwidth and the gains all moved.
#[test]
fn the_drawn_response_is_the_measured_one() {
    let cases: [&[(usize, f32)]; 4] = [
        &[],
        &[(PARAM_BANDWIDTH_HZ, 5_000.0), (PARAM_FILTER, 45.0)],
        &[(PARAM_BANDWIDTH_HZ, 15_000.0), (PARAM_BRILLIANCE, 40.0), (PARAM_OUTPUT_DB, -6.0)],
        &[(PARAM_INPUT_DB, -6.0), (PARAM_BRILLIANCE, -30.0), (PARAM_FILTER, 60.0)],
    ];
    for settings in cases {
        let mut params = default_natural_params();
        for &(index, value) in settings {
            params[index] = value;
        }
        let bandwidth = f64::from(params[PARAM_BANDWIDTH_HZ]);
        for hz in [40.0, 200.0, 1_000.0, 0.5 * bandwidth, 0.85 * bandwidth] {
            let measured = gain_db(FS, settings, hz);
            let drawn = response_db(&params, hz);
            assert!(
                (measured - drawn).abs() < 0.75,
                "{settings:?} at {hz:.0} Hz: measured {measured:.2} dB, drawn {drawn:.2} dB"
            );
        }
    }
}
