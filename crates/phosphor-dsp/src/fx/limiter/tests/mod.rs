//! The limiter's tests, and what they share: the signals that break
//! limiters, and two meters to read the result with — the house's own and
//! an ideal one.

mod clicks;
mod clip;
mod cpu;
mod distortion;
mod guarantee;
mod latency;
mod listen;
mod render;
mod styles;

use std::f64::consts::PI;

use super::*;

pub(super) const FS: f64 = 48_000.0;

pub(super) fn db(x: f64) -> f64 {
    20.0 * x.max(1e-30).log10()
}

pub(super) fn lin(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// A limiter at `fs` with `style` and the ceiling `ceiling_db`, every
/// control landed.
pub(super) fn limiter(fs: f64, style: usize, ceiling_db: f32) -> Limiter {
    let mut lim = Limiter::new(fs);
    let mut params = default_natural_params();
    recall(style, &mut params);
    params[PARAM_CEILING] = ceiling_db;
    for (i, v) in params.iter().enumerate() {
        lim.set_param_natural(i, *v);
    }
    lim.snap();
    lim.reset();
    lim
}

/// Run a stereo signal through in blocks of `block`, followed by a latency
/// of silence, and hand back the output with the latency taken off the
/// front: sample for sample against the input.
pub(super) fn run(lim: &mut Limiter, left: &[f32], right: &[f32], block: usize) -> (Vec<f32>, Vec<f32>) {
    let late = lim.latency();
    let mut l: Vec<f32> = left.iter().copied().chain(std::iter::repeat_n(0.0, late)).collect();
    let mut r: Vec<f32> = right.iter().copied().chain(std::iter::repeat_n(0.0, late)).collect();
    for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        lim.process(a, b);
    }
    (l.split_off(late), r.split_off(late))
}

/// The same signal in both channels.
pub(super) fn mono_run(lim: &mut Limiter, x: &[f32]) -> Vec<f32> {
    run(lim, x, x, 512).0
}

// ── Meters ──

/// The house meter's reading over a whole stereo signal, linear.
pub(super) fn house(left: &[f32], right: &[f32]) -> f64 {
    let mut meter = crate::meter::TruePeak::new();
    let interleaved: Vec<f32> = left.iter().zip(right).flat_map(|(a, b)| [*a, *b]).collect();
    meter.feed(&interleaved);
    f64::from(meter.peak())
}

/// An ideal reading of the waveform between the samples: 32 points a
/// sample, through a ±64-sample Blackman-windowed sinc. Far finer than any
/// meter needs to be, and too slow for anything but a test. Per sample,
/// the highest point of the interval after it, in either channel.
pub(super) fn ideal_trace(left: &[f32], right: &[f32]) -> Vec<f64> {
    const OS: usize = 32;
    const HALF: i64 = 64;
    let width = (2 * HALF + 1) as usize;
    let mut table = vec![0.0f64; OS * width];
    for f in 0..OS {
        let fraction = f as f64 / OS as f64;
        for (i, k) in (-HALF..=HALF).enumerate() {
            let x = fraction - k as f64;
            let sinc = if x.abs() < 1e-12 { 1.0 } else { (PI * x).sin() / (PI * x) };
            let t = (x / (HALF as f64 + 1.0) + 1.0) / 2.0;
            let w = 0.42 - 0.5 * (2.0 * PI * t).cos() + 0.08 * (4.0 * PI * t).cos();
            table[f * width + i] = sinc * w;
        }
    }
    let n = left.len();
    let mut out = vec![0.0f64; n];
    for channel in [left, right] {
        let padded: Vec<f64> = std::iter::repeat_n(0.0, HALF as usize)
            .chain(channel.iter().map(|&v| f64::from(v)))
            .chain(std::iter::repeat_n(0.0, HALF as usize + 1))
            .collect();
        for (i, slot) in out.iter_mut().enumerate() {
            let window = &padded[i..i + width];
            let mut top = f64::from(channel[i].abs());
            for f in 0..OS {
                let row = &table[f * width..(f + 1) * width];
                let s: f64 = row.iter().zip(window).map(|(a, b)| a * b).sum();
                top = top.max(s.abs());
            }
            *slot = slot.max(top);
        }
    }
    out
}

/// The ideal reading of a whole signal, linear.
pub(super) fn ideal(left: &[f32], right: &[f32]) -> f64 {
    ideal_trace(left, right).into_iter().fold(0.0, f64::max)
}

// ── Signals ──

pub(super) fn sine(f: f64, amp: f64, seconds: f64, phase: f64, fs: f64) -> Vec<f32> {
    (0..(seconds * fs) as usize).map(|n| (amp * (2.0 * PI * f * n as f64 / fs + phase).sin()) as f32).collect()
}

pub(super) fn noise(n: usize, amp: f64, seed: u64) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (amp * (((s >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0)) as f32
        })
        .collect()
}

/// A windowed-sinc low-pass, for band-limiting test signals.
pub(super) fn lowpass(x: &[f64], cut: f64, fs: f64) -> Vec<f64> {
    let taps = 255usize;
    let fc = cut / fs;
    let h: Vec<f64> = (0..taps)
        .map(|k| {
            let m = k as f64 - (taps - 1) as f64 / 2.0;
            let s = if m == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * m).sin() / (PI * m) };
            let t = k as f64 / (taps - 1) as f64;
            s * (0.42 - 0.5 * (2.0 * PI * t).cos() + 0.08 * (4.0 * PI * t).cos())
        })
        .collect();
    (0..x.len()).map(|i| (0..taps).filter(|&k| i + (taps - 1) / 2 >= k && i + (taps - 1) / 2 - k < x.len()).map(|k| h[k] * x[i + (taps - 1) / 2 - k]).sum()).collect()
}

/// Noise band-limited to `cut`, scaled to sample peak `peak`: a bright mix
/// rather than a test pattern.
pub(super) fn bright_noise(n: usize, cut: f64, peak: f64, fs: f64) -> Vec<f32> {
    bright_noise_seeded(n, cut, peak, fs, 11)
}

/// [`bright_noise`] from a chosen seed.
pub(super) fn bright_noise_seeded(n: usize, cut: f64, peak: f64, fs: f64, seed: u64) -> Vec<f32> {
    let raw: Vec<f64> = noise(n, 1.0, seed).iter().map(|&v| f64::from(v)).collect();
    let y = lowpass(&raw, cut, fs);
    let top = y.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    y.iter().map(|v| (v / top * peak) as f32).collect()
}

/// EBU Tech 3341's true-peak cases 15 to 23, as the document specifies
/// them, at `fs`.
pub(super) fn tech3341(case: u32, fs: f64) -> Vec<f32> {
    let n = (0.5 * fs) as usize;
    let fade = (0.01 * fs) as usize;
    let taper = |i: usize| if i < fade { i as f64 / fade as f64 } else if i + fade > n { (n - i) as f64 / fade as f64 } else { 1.0 };
    let tone = |f: f64, a: f64, phase_deg: f64| -> Vec<f32> {
        (0..n).map(|i| (taper(i) * a * (2.0 * PI * f * i as f64 / fs + phase_deg.to_radians()).sin()) as f32).collect()
    };
    match case {
        15 => tone(fs / 4.0, 0.5, 0.0),
        16 => tone(fs / 4.0, 0.5, 45.0),
        17 => tone(fs / 6.0, 0.5, 60.0),
        18 => tone(fs / 8.0, 0.5, 67.5),
        19 => tone(fs / 4.0, 1.41, 45.0),
        _ => {
            // A sixth of the rate at half scale with one period of a quarter
            // of it at full scale, made at four times the rate, low-passed
            // and taken one sample in four from offset 0 to 3.
            let offset = (case - 20) as usize;
            let fs4 = 4.0 * fs;
            let n4 = 4 * n;
            let middle = n4 / 2;
            let period = (fs4 / (fs / 4.0)) as usize;
            let mut phase = 0.0f64;
            let hi: Vec<f64> = (0..n4)
                .map(|i| {
                    let (f, a) = if (middle..middle + period).contains(&i) { (fs / 4.0, 1.0) } else { (fs / 6.0, 0.5) };
                    let v = a * phase.sin();
                    phase += 2.0 * PI * f / fs4;
                    v
                })
                .collect();
            let smooth = lowpass(&hi, 0.45 * fs, fs4);
            (0..n).map(|i| (smooth[(4 * i + offset).min(n4 - 1)] * taper(i)) as f32).collect()
        }
    }
}

/// The pathological inter-sample peak: the signs of sinc(k + ½), ±16
/// samples, at sample amplitude `amp`.
pub(super) fn sinc_burst(amp: f64, fs: f64) -> Vec<f32> {
    let n = (0.3 * fs) as usize;
    let c = n / 2;
    let mut x = vec![0.0f32; n];
    for k in -16i64..16 {
        let t = k as f64 + 0.5;
        x[(c as i64 + k) as usize] = (amp * ((PI * t).sin() / (PI * t)).signum()) as f32;
    }
    x
}

/// Silence, then a 1 kHz tone at `amp`.
pub(super) fn step(amp: f64, fs: f64) -> Vec<f32> {
    let mut x = vec![0.0f32; (0.1 * fs) as usize];
    x.extend(sine(1000.0, amp, 0.2, 0.3, fs));
    x
}

/// A drum loop with a bass under it: a kick on the beat, a snare off it,
/// sixteenth hats and a sustained 55 Hz note.
pub(super) fn drum_loop(seconds: f64, fs: f64) -> Vec<f32> {
    let n = (seconds * fs) as usize;
    let hiss = noise(n, 1.0, 5);
    let beat = (0.5 * fs) as usize;
    (0..n)
        .map(|i| {
            let tb = (i % beat) as f64 / fs;
            let kick = 0.9 * (-tb / 0.25).exp() * (2.0 * PI * (45.0 * tb + 60.0 * (1.0 - (-tb / 0.03).exp()) * 0.03)).sin();
            let ts = ((i + beat / 2) % beat) as f64 / fs;
            let snare = 0.5 * (-ts / 0.08).exp() * (f64::from(hiss[i]) + 0.6 * (2.0 * PI * 190.0 * ts).sin());
            let th = (i % (beat / 4)) as f64 / fs;
            let hat = 0.15 * (-th / 0.015).exp() * f64::from(hiss[(i * 7) % n]);
            let bass = 0.25 * (2.0 * PI * 55.0 * i as f64 / fs).sin();
            (kick + snare + hat + bass) as f32
        })
        .collect()
}

/// Every signal the ceiling is tested on, named, at `fs`, driven so its
/// peaks sit about 12 dB over a −1 dB ceiling.
pub(super) fn torture(fs: f64) -> Vec<(String, Vec<f32>)> {
    let mut out: Vec<(String, Vec<f32>)> = (15..=23).map(|c| (format!("Tech 3341 #{c}"), tech3341(c, fs).iter().map(|v| v * 4.0).collect())).collect();
    out.push(("sinc burst".into(), sinc_burst(lin(11.0), fs)));
    out.push(("white noise".into(), noise((0.3 * fs) as usize, 4.0, 7)));
    out.push(("noise to 20 kHz".into(), bright_noise((0.3 * fs) as usize, 20_000.0f64.min(0.45 * fs), 4.0, fs)));
    out.push(("noise to 16 kHz".into(), bright_noise((0.3 * fs) as usize, 16_000.0, 4.0, fs)));
    out.push(("step".into(), step(4.0, fs)));
    let drums = drum_loop(1.5, fs);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    out.push(("drum loop".into(), drums.iter().map(|v| v / top * 4.0).collect()));
    out
}
