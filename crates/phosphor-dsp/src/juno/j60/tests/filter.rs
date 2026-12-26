//! The IR3109 ladder at the 60's cutoff law, and the high-pass corners.

use super::*;

/// Magnitude of the response of `f` at `hz`, by impulse response.
fn magnitude_at(response: &[f64], hz: f64, sr: f64) -> f64 {
    let w = TWO_PI * hz / sr;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in response.iter().enumerate() {
        let p = w * n as f64;
        re += v * p.cos();
        im -= v * p.sin();
    }
    (re * re + im * im).sqrt()
}

fn filter_response(cutoff_norm: f64, res: f64) -> Vec<f64> {
    let mut f = JunoFilter::new();
    (0..16384)
        .map(|i| f.process(if i == 0 { 1e-3 } else { 0.0 }, cutoff_norm, res, 44100.0) / 1e-3)
        .collect()
}

#[test]
fn the_filter_is_four_pole_at_the_frequency_it_says() {
    // The shape was always four poles; the frequency was not. A naive
    // integrator puts a section half an octave-count below its
    // coefficient, so the slider marked 316 Hz measured 74 Hz at -3 dB
    // where four poles put it at 137, and the response at the marked
    // frequency was 27 dB down instead of 12.
    //
    // The reference is the analog cascade itself, 1/(1+(f/f0)^2)^2, which
    // is 12 dB down at the cutoff and only reaches its full 24 dB/octave
    // well above it — 21.3 dB across the first octave, 23.3 across the
    // second. Matching the curve is the stronger claim than matching an
    // asymptote.
    let sr = 44100.0;
    for norm in [0.3, 0.5] {
        let ir = filter_response(norm, 0.0);
        let f0 = cutoff_hz(norm);
        let at_dc = magnitude_at(&ir, 5.0, sr);
        for multiple in [1.0f64, 2.0, 4.0, 8.0] {
            let want = -40.0 * (1.0 + multiple * multiple).log10();
            let got = 20.0 * (magnitude_at(&ir, f0 * multiple, sr) / at_dc).log10();
            assert!(
                (got - want).abs() < 0.6,
                "cutoff {f0:.0} Hz at {multiple}x: {got:.1} dB, four poles owe {want:.1} dB"
            );
        }
    }
}

#[test]
fn resonance_peaks_and_then_oscillates() {
    let sr = 44100.0;
    let norm = 0.5;
    let f0 = cutoff_hz(norm);
    let flat = filter_response(norm, 0.0);
    let mut previous = 20.0 * (magnitude_at(&flat, f0, sr) / magnitude_at(&flat, 5.0, sr)).log10();
    for res in [0.4, 0.7, 0.9] {
        let ir = filter_response(norm, res);
        let peak = 20.0 * (magnitude_at(&ir, f0, sr) / magnitude_at(&flat, 5.0, sr)).log10();
        assert!(peak > previous + 3.0, "resonance {res} added {:.1} dB", peak - previous);
        previous = peak;
    }
    // Self-oscillation: kicked once, still ringing a second later with no
    // input at all.
    let mut f = JunoFilter::new();
    for _ in 0..64 { f.process(0.5, norm, 1.0, sr); }
    let mut tail = 0.0f64;
    for i in 0..(sr as usize) {
        let out = f.process(0.0, norm, 1.0, sr);
        if i > sr as usize - 4410 { tail = tail.max(out.abs()); }
    }
    assert!(tail > 0.01, "the filter does not self-oscillate: tail {tail:.5}");
}

#[test]
fn a_self_oscillating_filter_rings_at_its_corner() {
    // The loop's half-sample delay used to pull the ring flat by about
    // (π/2)·f/sr — 3% at 1 kHz at 48 kHz, a third of a semitone. Bank 7's
    // patches play the ring as their note.
    let sr = 48_000.0;
    for corner in [250.0, 1_000.0, 2_000.0] {
        let norm = (corner / 10.0f64).log10() / 3.0;
        let mut f = JunoFilter::new();
        f.start(1.0);
        let out: Vec<f64> = (0..(sr as usize)).map(|_| f.process(0.0, norm, 1.0, sr)).collect();
        let tail = &out[out.len() / 2..];
        let ups: Vec<usize> = (1..tail.len()).filter(|&i| tail[i - 1] <= 0.0 && tail[i] > 0.0).collect();
        let hz = (ups.len() - 1) as f64 * sr / (ups[ups.len() - 1] - ups[0]) as f64;
        assert!((hz / corner - 1.0).abs() < 0.01, "a ring meant for {corner} Hz is at {hz:.1} Hz");
    }
}

#[test]
fn the_tabulated_gain_is_the_gain() {
    // Across the whole slider, three resonances and three rates, within a
    // hundred-thousandth of the `powf` and `tan` it stands in for.
    for sr in [44_100.0, 48_000.0, 96_000.0] {
        for resonance in [0.0, 0.5, 1.0] {
            for step in 0..=1_000 {
                let norm = f64::from(step) / 1_000.0;
                let (table, exact) = (table_gain(norm, resonance, sr), exact_gain(norm, resonance, sr));
                assert!((table / exact - 1.0).abs() < 1e-5, "{sr} Hz, res {resonance}, slider {norm}: {table} for {exact}");
            }
        }
    }
}

#[test]
fn the_tabulated_gain_is_not_heard() {
    // The fastest sweep the panel makes — the envelope's quickest decay,
    // 2 ms from wide open to a low corner, at strong resonance — through
    // the voice's filter and through the exact gain every sample, on a
    // sawtooth: what the tables add is far under anything heard.
    let sr = 48_000.0;
    let resonance = 0.8;
    let cutoff = |n: usize| 0.2 + 0.7 * (-(n as f64) / (0.002 * sr / 3.5)).exp();
    let saw = |n: usize| 2.0 * ((n as f64 * 220.0 / sr).fract()) - 1.0;
    let (mut voice, mut exact) = (JunoFilter::new(), Ladder::new());
    let (mut error, mut signal) = (0.0f64, 0.0f64);
    for n in 0..4_800 {
        let a = voice.process(saw(n) * 0.5, cutoff(n), resonance, sr);
        let b = exact.process(saw(n) * 0.5, exact_gain(cutoff(n), resonance, sr), resonance);
        error += (a - b).powi(2);
        signal += b.powi(2);
    }
    let db = 10.0 * (error / signal).log10();
    assert!(db < -90.0, "the tables add {db:.1} dB of difference");
}

#[test]
fn the_hpf_corners_are_the_measured_ones() {
    // 154, 339 and 720 Hz on a Juno-60. The first of the three used to be
    // 225 Hz, which is the Juno-106's corner, not this instrument's.
    let sr = 44100.0;
    for (position, want) in HPF_CORNERS.iter().enumerate() {
        let mut h = JunoHpf::new();
        let ir: Vec<f64> = (0..16384)
            .map(|i| h.process(if i == 0 { 1.0 } else { 0.0 }, position as u8 + 1, sr))
            .collect();
        let passband = magnitude_at(&ir, 15000.0, sr);
        let at_corner = magnitude_at(&ir, *want, sr);
        let drop = 20.0 * (at_corner / passband).log10();
        assert!((drop + 3.0).abs() < 0.3, "position {position}: {drop:.2} dB at {want} Hz");
        let a = magnitude_at(&ir, want / 4.0, sr);
        let b = magnitude_at(&ir, want / 8.0, sr);
        let slope = 20.0 * (a / b).log10();
        assert!((slope - 6.0).abs() < 0.5, "position {position}: {slope:.1} dB/oct");
    }
    let mut h = JunoHpf::new();
    assert_eq!(h.process(0.7, 0, sr), 0.7, "position 0 is not a bypass");
}
