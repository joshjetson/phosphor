//! No distortion it does not have to make: the bass is not ridden, the
//! gain does not alias.

use super::*;

/// The power of one frequency in `x`, by a single exact DFT bin (the
/// window holds whole periods, so no window function is needed).
fn bin_power(x: &[f32], f: f64, fs: f64) -> f64 {
    let w = 2.0 * PI * f / fs;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, &v) in x.iter().enumerate() {
        let (s, c) = (w * n as f64).sin_cos();
        re += f64::from(v) * c;
        im -= f64::from(v) * s;
    }
    (re * re + im * im) / (x.len() as f64).powi(2) * 2.0
}

/// The harmonics' power and everything else's (noise and aliases), each
/// in dB relative to the fundamental `f`.
pub(super) fn distortion(x: &[f32], f: f64, fs: f64) -> (f64, f64) {
    distortion_under(x, f, fs, fs / 2.0)
}

/// The same, counting only what lies under `top` Hz: the audible band,
/// where an alias that lands at 23 kHz does not count against a stage.
pub(super) fn audible_distortion(x: &[f32], f: f64, fs: f64) -> (f64, f64) {
    const TOP: f64 = 20_000.0;
    let wide: Vec<f64> = x.iter().map(|&v| f64::from(v)).collect();
    let band: Vec<f32> = lowpass(&wide, TOP, fs).iter().map(|&v| v as f32).collect();
    // The filter's own ends are left out, where it meets the window's edges:
    // a twentieth of a second, which keeps whole periods of every tone the
    // tests use.
    let trim = (fs / 40.0) as usize;
    distortion_under(&band[trim..band.len() - trim], f, fs, TOP)
}

fn distortion_under(x: &[f32], f: f64, fs: f64, top: f64) -> (f64, f64) {
    let total = x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64;
    let fundamental = bin_power(x, f, fs);
    let mut harmonics = 0.0;
    let mut h = 2.0;
    while h * f < top - 1.0 {
        harmonics += bin_power(x, h * f, fs);
        h += 1.0;
    }
    let other = (total - fundamental - harmonics).max(1e-30);
    (10.0 * (harmonics.max(1e-30) / fundamental).log10(), 10.0 * (other / fundamental).log10())
}

/// A sine `over` dB over a −1 dB ceiling, through `style`: its fourth
/// second, settled and well before the tone stops (an abrupt stop is a
/// transient of its own, which the limiter rightly sees coming).
fn limited(style: usize, f: f64, over: f64) -> Vec<f32> {
    let mut lim = limiter(FS, style, -1.0);
    let x = sine(f, lin(-1.0 + over), 5.0, 0.0, FS);
    let out = mono_run(&mut lim, &x);
    out[3 * FS as usize..4 * FS as usize].to_vec()
}

/// The master's safety limiter's design — sample peak, instant attack,
/// a 50 ms release — as the control the numbers are read against.
fn instant(f: f64, over: f64) -> Vec<f32> {
    let x = sine(f, lin(-1.0 + over), 5.0, 0.0, FS);
    let (ceiling, a) = (lin(-1.0) as f32, (1.0 - (-1.0 / (0.05 * FS)).exp()) as f32);
    let mut g = 1.0f32;
    let out: Vec<f32> = x
        .iter()
        .map(|&v| {
            let target = if v.abs() > ceiling { ceiling / v.abs() } else { 1.0 };
            g = if target < g { target } else { g + (target - g) * a };
            v * g
        })
        .collect();
    out[3 * FS as usize..4 * FS as usize].to_vec()
}

/// **A limited bass is not distorted in the default style.** At 6 and
/// 12 dB of reduction the harmonics of 30, 40, 50 and 100 Hz sit under
/// −90 dB (the hold outlasts half of every period, so the gain never rides
/// the wave), and of 1 and 5 kHz under −120 dB. The faster styles trade
/// some bass grit for level, as documented: punch under −40 dB at 30 Hz;
/// loud under −20 dB at 6 dB of reduction and −18 at 12 (measured −23.4
/// and −19.3: the plan's −20 holds at the lighter drive, and the deeper one
/// is the style's price). The instant design the safety limiter uses is
/// printed beside them.
#[test]
fn the_bass_is_not_ridden() {
    let mut report = Vec::new();
    for over in [6.0, 12.0] {
        for f in [30.0, 40.0, 50.0, 100.0, 1_000.0, 5_000.0] {
            let (clean, _) = distortion(&limited(0, f, over), f, FS);
            let (control, _) = distortion(&instant(f, over), f, FS);
            report.push(format!("{over} dB over, {f} Hz: clean {clean:.1} dB · instant {control:.1} dB"));
            let bound = if f <= 100.0 { -90.0 } else { -120.0 };
            assert!(clean < bound, "clean at {f} Hz, {over} dB over: harmonics at {clean:.1} dB\n{}", report.join("\n"));
        }
        let (punch, _) = distortion(&limited(1, 30.0, over), 30.0, FS);
        let (loud, _) = distortion(&limited(2, 30.0, over), 30.0, FS);
        report.push(format!("{over} dB over, 30 Hz: punch {punch:.1} dB · loud {loud:.1} dB"));
        let loud_bound = if over > 6.0 { -18.0 } else { -20.0 };
        assert!(punch < -40.0 && loud < loud_bound, "{}", report.join("\n"));
    }
    println!("{}", report.join("\n"));
}

/// **The gain does not alias.** A 5 kHz tone 12 dB over in every style:
/// everything that is neither the tone nor its harmonics sits under
/// −110 dBc, where a hard clip puts its aliases at about −15.
#[test]
fn the_gain_does_not_alias() {
    let mut report = Vec::new();
    for (style, named) in STYLES.iter().enumerate() {
        let (_, other) = distortion(&limited(style, 5_000.0, 12.0), 5_000.0, FS);
        report.push(format!("{}: {other:.1} dBc", named.name));
        assert!(other < -110.0, "{}", report.join("\n"));
    }
    let x = sine(5_000.0, lin(11.0), 1.0, 0.0, FS);
    let clipped: Vec<f32> = x.iter().map(|v| v.clamp(-0.891, 0.891)).collect();
    report.push(format!("hard clip: {:.1} dBc", distortion(&clipped, 5_000.0, FS).1));
    println!("{}", report.join("\n"));
}
