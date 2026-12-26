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
