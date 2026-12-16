//! Signals and measurements the stretchers' tests share.

use phosphor_plugin::sample::SamplePcm;

pub const SR: f32 = 48_000.0;

pub fn mono(data: Vec<f32>) -> SamplePcm {
    SamplePcm { data, channels: 1, sample_rate: SR }
}

pub fn sine(hz: f32, frames: usize) -> Vec<f32> {
    (0..frames).map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / SR).sin()).collect()
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// The biggest step between neighbouring samples — a click is a step the
/// signal around it does not take.
pub fn max_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// Three one-pole passes at a few hundred hertz: enough to leave a saw's
/// fundamental as the one thing crossing zero.
pub fn lowpass(x: &[f32]) -> Vec<f32> {
    let a = 1.0 - (-std::f32::consts::TAU * 300.0 / SR).exp();
    let mut out = x.to_vec();
    for _ in 0..3 {
        let mut y = 0.0;
        for v in &mut out {
            y += a * (*v - y);
            *v = y;
        }
    }
    out
}

/// The frequency of the signal's main cycle, from the median distance
/// between rising zero crossings over its middle half. The median, so that
/// the odd extra crossing at a crossfade cannot move the answer.
pub fn dominant_hz(x: &[f32]) -> f32 {
    let (a, b) = (x.len() / 4, x.len() * 3 / 4);
    let mut crossings = Vec::new();
    for i in a.max(1)..b {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            crossings.push((i - 1) as f32 + x[i - 1].abs() / (x[i - 1].abs() + x[i]).max(1e-12));
        }
    }
    let mut gaps: Vec<f32> = crossings.windows(2).map(|w| w[1] - w[0]).collect();
    if gaps.is_empty() {
        return 0.0;
    }
    gaps.sort_by(f32::total_cmp);
    SR / gaps[gaps.len() / 2]
}
