//! The promise: the line holds, on every signal that breaks limiters, in
//! every style, at every common rate, and under automation.

use super::*;

/// **Over the line by the house meter: never.** Every torture signal, and
/// bright noise of two colours, in every style, at ceilings of −1, −6 and
/// −0.1 dB, at 44.1, 48 and 96 kHz: the meter on the master panel and the
/// export card reads the output under the ceiling, and no sample is over it
/// at all.
#[test]
fn the_house_meter_never_reads_over() {
    let mut worst = f64::NEG_INFINITY;
    for fs in [44_100.0, 48_000.0, 96_000.0] {
        let mut signals = torture(fs);
        for (seed, cut) in [(107, 8_000.0), (101, 14_000.0)] {
            signals.push((format!("noise to {cut} Hz"), bright_noise_seeded((0.25 * fs) as usize, cut, 4.0, fs, seed)));
        }
        for (style, named) in STYLES.iter().enumerate() {
            for ceiling in [-1.0f32, -6.0, -0.1] {
                let line = f64::from(line(ceiling));
                for (name, x) in &signals {
                    let mut lim = limiter(fs, style, ceiling);
                    let out = mono_run(&mut lim, x);
                    let over = db(house(&out, &out)) - db(line);
                    let sample = out.iter().fold(0.0f64, |m, v| m.max(f64::from(v.abs())));
                    worst = worst.max(over);
                    assert!(over <= 0.0, "{name}, {} at {ceiling} dB, {fs} Hz: house meter {over:+.5} dB over", named.name);
                    assert!(sample < line, "{name}: a sample {sample:.6} over the line {line:.6}");
                }
            }
        }
    }
    println!("house meter, worst: {worst:+.4} dB re the line");
}

/// **Over the line by an ideal reconstruction: a few hundredths at most.**
/// The plan asked for a hundredth on the test tones, bright noise and a
/// drum loop in the default style and a tenth on everything; measured, the
/// tones and band-limited noise are within a thousandth in every style
/// (the fine look finds their crests exactly), the drum loop within a
/// hundredth, and everything — white noise up to Nyquist, the pathological
/// burst, the fastest style — within five hundredths.
#[test]
fn an_ideal_reconstruction_stays_within_hundredths() {
    let signals = torture(FS);
    let mut report = Vec::new();
    let mut failed = Vec::new();
    for (style, named) in STYLES.iter().enumerate() {
        for (name, x) in &signals {
            let mut lim = limiter(FS, style, -1.0);
            let out = mono_run(&mut lim, x);
            let over = db(ideal(&out, &out)) - db(f64::from(line(-1.0)));
            let band_limited = name.starts_with("Tech") || name.starts_with("noise to") || name == "step";
            let bound = if band_limited {
                0.001
            } else if style == 0 && name == "drum loop" {
                0.01
            } else {
                0.05
            };
            report.push(format!("{:6} {name:18} {over:+.4} (bound {bound})", named.name));
            if over > bound {
                failed.push(report.last().cloned().unwrap_or_default());
            }
        }
    }
    println!("{}", report.join("\n"));
    assert!(failed.is_empty(), "over an ideal reading:\n{}", failed.join("\n"));
}

/// **No overshoot, ever, under automation.** A minute of loud noise with
/// the gain, the ceiling and the style moved at random every few
/// milliseconds: no sample over the line it was limited to, the house
/// meter never over the higher of the ceilings in play, and the ideal
/// reading within the same hundredths. A ceiling coming down may leave
/// what is already on its way at the old line — that is what "the higher
/// of the two" allows.
#[test]
fn automation_never_lets_a_peak_through() {
    let fs = FS;
    let mut lim = limiter(fs, 0, -1.0);
    let late = lim.latency();
    let mut seed = 99u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    let seconds = 60.0;
    let x = noise((seconds * fs) as usize, 2.0, 3);
    let block = 128;
    let (mut left, mut right) = (x.clone(), x.clone());
    // The line each block was set to, for every sample of the output.
    let mut lines = Vec::with_capacity(x.len());
    let mut current = line(-1.0);
    for (a, b) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        if next(4) == 0 {
            lim.set_param_natural(PARAM_GAIN, next(240) as f32 / 10.0);
            lim.set_param_natural(PARAM_CEILING, -(next(120) as f32) / 10.0);
            lim.set_param_natural(PARAM_STYLE, next(4) as f32);
            current = line(lim.param_natural(PARAM_CEILING));
        }
        lines.extend(std::iter::repeat_n(current, a.len()));
        lim.process(a, b);
    }
    // The line a sample may reach: the highest set from when it went in to
    // when it came out, and the house's glide after it.
    let glide = (0.1 * fs) as usize;
    let allowed: Vec<f64> = (late..left.len())
        .map(|n| f64::from(lines[n.saturating_sub(late + glide)..=n].iter().copied().fold(0.0f32, f32::max)))
        .collect();
    let out = &left[late..];
    for (n, (v, line)) in out.iter().zip(&allowed).enumerate() {
        assert!(f64::from(v.abs()) < *line, "sample {n} at {v} over {line}");
    }
    // The meter's reading, interval by interval, against the line there.
    let phases = crate::meter::true_peak::meter_phases();
    let mut worst_house = f64::NEG_INFINITY;
    for n in 12..out.len() {
        let reading = phases.iter().map(|p| (0..12).map(|j| f64::from(p[j] * out[n - j])).sum::<f64>().abs()).fold(0.0, f64::max);
        worst_house = worst_house.max(db(reading) - db(allowed[n.saturating_sub(6)].max(allowed[n])));
    }
    assert!(worst_house <= 0.0, "the house meter read {worst_house:+.5} dB over");
    // The ideal reading on the first ten seconds (a minute of it is slow).
    let span = (10.0 * fs) as usize;
    let trace = ideal_trace(&out[..span], &out[..span]);
    let worst_ideal = trace.iter().zip(&allowed).map(|(v, line)| db(*v) - db(*line)).fold(f64::NEG_INFINITY, f64::max);
    assert!(worst_ideal <= 0.05, "an ideal reading went {worst_ideal:+.4} dB over");
    println!("automation: house {worst_house:+.4}, ideal {worst_ideal:+.4} dB re the line");
}
