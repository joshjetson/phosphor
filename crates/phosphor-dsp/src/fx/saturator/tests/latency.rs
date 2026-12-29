//! The delay the saturator declares is the delay it has: measured by
//! cross-correlation at three rates, a dry copy held back by it nulls the
//! saturator where the curve is straight, and bypassed it passes its input
//! held back by exactly that, so the mix never moves.

use super::*;

/// Where `out` lines up with `input`: the lag of the largest
/// cross-correlation within 64 samples.
fn measured_lag(input: &[f32], out: &[f32]) -> usize {
    (0..64)
        .max_by(|&a, &b| {
            let c = |lag: usize| input.iter().zip(&out[lag..]).map(|(x, y)| f64::from(*x) * f64::from(*y)).sum::<f64>();
            c(a).total_cmp(&c(b))
        })
        .unwrap()
}

/// Quiet noise, where every curve is a straight line.
fn quiet_noise(n: usize) -> Vec<f32> {
    (0..n).map(|i| (0.003 * crate::noise::white_noise(i as u64 * 11 + 5)) as f32).collect()
}

#[test]
fn the_declared_delay_is_the_measured_one() {
    for rate in [44_100.0, 48_000.0, 96_000.0] {
        let input = quiet_noise(32_768);
        let mut s = Saturator::new(rate);
        s.set_param_natural(PARAM_DRIVE, 0.0);
        s.snap();
        let (mut l, mut r) = (input.clone(), input.clone());
        s.process(&mut l, &mut r);
        let lag = measured_lag(&input[..input.len() - 64], &l);
        println!("at {rate} Hz the saturator lines up at {lag} samples (declares {LATENCY})");
        assert_eq!(lag, LATENCY, "at {rate} Hz");
    }
}

/// **A dry copy and a saturated copy add up without combing** when the dry
/// is held back by the declared delay, as the mix holds it, and the curve
/// is straight. Undeclared, the 11 samples between them notched the sum
/// out at 2.2 kHz. Declared, the sum stays within half a decibel of twice
/// the input from 100 Hz to 15 kHz. Through the middle of the band the
/// two copies null at least 20 dB down. What is left there is the
/// halfbands' fraction of a sample, and at the low end the output's DC
/// blocker, which a saturator with a bias needs.
#[test]
fn a_dry_copy_held_back_by_it_adds_up_without_combing() {
    let n = 48_000;
    let tail = |x: &[f32]| crate::testkit::rms(&x[n / 2..n - 64]);
    for hz in [100.0, 300.0, 1_000.0, 2_182.0, 3_000.0, 5_000.0, 10_000.0, 15_000.0] {
        let input = sine(hz, 0.003, n);
        let mut s = saturator(&[(PARAM_MODE, mode_index(Mode::Tape)), (PARAM_DRIVE, 0.0), (PARAM_AUTO, 0.0)]);
        let out = render(&mut s, &input, 512);
        let sum: Vec<f32> = out[LATENCY..].iter().zip(&input).map(|(w, d)| w + d).collect();
        let residue: Vec<f32> = out[LATENCY..].iter().zip(&input).map(|(w, d)| w - d).collect();
        let level = db(tail(&sum) / tail(&input)) - db(2.0);
        let null = db(tail(&residue) / tail(&input));
        println!("{hz:>6} Hz: the sum {level:+.2} dB from twice, the null {null:.1} dB");
        assert!(level.abs() < 0.5, "{hz} Hz: the sum is {level:+.2} dB from twice");
        if (300.0..=3_000.0).contains(&hz) {
            assert!(null < -20.0, "{hz} Hz: the two copies left {null:.1} dB");
        }
    }
}

/// **Bypassed, it keeps its delay**: once the switch lands, the input held
/// back by exactly [`LATENCY`], to the bit.
#[test]
fn a_bypassed_saturator_keeps_its_delay() {
    let input = quiet_noise(20_000).iter().map(|v| v * 100.0).collect::<Vec<f32>>();
    let mut s = saturator(&[(PARAM_DRIVE, 24.0)]);
    s.set_bypassed(true);
    let out = render(&mut s, &input, 256);
    for i in 2_000..input.len() {
        assert_eq!(out[i].to_bits(), input[i - LATENCY].to_bits(), "sample {i}");
    }
}
