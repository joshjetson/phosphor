//! The utility measured: a wire at its defaults, each stage what it says,
//! bass mono leaving the mid alone, no clicks, any block size.

use super::*;

const FS: f64 = 48_000.0;

fn utility(settings: &[(usize, f32)]) -> Utility {
    let mut u = Utility::new(FS);
    for &(index, value) in settings {
        u.set_param_natural(index, value);
    }
    u.snap();
    u
}

/// A stereo program: different noise on each side, a tone under both.
fn program(n: usize) -> (Vec<f32>, Vec<f32>) {
    let l = (0..n).map(|i| (0.3 * crate::noise::white_noise(i as u64 * 2) + 0.2 * (i as f64 * 0.01).sin()) as f32).collect();
    let r = (0..n).map(|i| (0.3 * crate::noise::white_noise(i as u64 * 2 + 1) + 0.2 * (i as f64 * 0.01).sin()) as f32).collect();
    (l, r)
}

fn run(u: &mut Utility, (l, r): &(Vec<f32>, Vec<f32>), block: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (l.clone(), r.clone());
    for (a, b) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        u.process(a, b);
    }
    (l, r)
}

fn same_bits(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// **A default utility is a wire, to the bit** — and so is one whose
/// controls were moved and moved back: every ramp lands on its identity
/// and its stage steps out again.
#[test]
fn the_defaults_are_a_wire() {
    let input = program(20_000);
    let out = run(&mut utility(&[]), &input, 256);
    assert!(same_bits(&out.0, &input.0) && same_bits(&out.1, &input.1), "the default utility changed the sound");

    let mut u = utility(&[]);
    for (index, value) in [(PARAM_GAIN, 7.5), (PARAM_PAN, -40.0), (PARAM_WIDTH, 160.0), (PARAM_BASS_MONO, 1.0), (PARAM_INVERT_LEFT, 1.0), (PARAM_DC, 1.0), (PARAM_CHANNELS, 3.0)] {
        u.set_param_natural(index, value);
    }
    run(&mut u, &input, 256);
    for (index, &value) in default_natural_params().iter().enumerate() {
        u.set_param_natural(index, value);
    }
    run(&mut u, &input, 256);
    let back = run(&mut u, &input, 256);
    assert!(same_bits(&back.0, &input.0) && same_bits(&back.1, &input.1), "moved and moved back, it is not a wire");
}

/// The gain is the gain: ±36 dB to within a thousandth of a decibel.
#[test]
fn the_gain_is_exact() {
    for db in [-36.0f32, -6.0, 6.0, 36.0] {
        let input = (vec![0.01f32; 2_000], vec![0.01f32; 2_000]);
        let out = run(&mut utility(&[(PARAM_GAIN, db)]), &input, 128);
        let heard = 20.0 * (f64::from(out.0[1_999]) / 0.01).log10();
        assert!((heard - f64::from(db)).abs() < 1.0e-3, "{db} dB came out {heard}");
    }
}

/// Width 0 is mono, both sides the same; 200 % doubles the side.
#[test]
fn width_runs_from_mono_to_twice_as_wide() {
    let input = program(4_000);
    let mono = run(&mut utility(&[(PARAM_WIDTH, 0.0)]), &input, 256);
    assert!(same_bits(&mono.0, &mono.1), "width 0 is not mono");
    let wide = run(&mut utility(&[(PARAM_WIDTH, 200.0)]), &input, 256);
    for i in 0..4_000 {
        let side_in = 0.5 * (f64::from(input.0[i]) - f64::from(input.1[i]));
        let side_out = 0.5 * (f64::from(wide.0[i]) - f64::from(wide.1[i]));
        assert!((side_out - 2.0 * side_in).abs() < 1.0e-6, "sample {i}");
    }
}

/// **Bass mono leaves the mid alone**: a centred bass comes through to the
/// bit, a bass only on the side is gone below the corner, and the side an
/// octave and more above it is as it was.
#[test]
fn bass_mono_monos_the_side_and_leaves_the_mid() {
    let n = FS as usize;
    let tone = |hz: f64, i: usize| (0.4 * (std::f64::consts::TAU * hz * i as f64 / FS).sin()) as f32;
    let settings = [(PARAM_BASS_MONO, 1.0), (PARAM_BASS_HZ, 120.0)];
    let centred: (Vec<f32>, Vec<f32>) = ((0..n).map(|i| tone(50.0, i)).collect(), (0..n).map(|i| tone(50.0, i)).collect());
    let out = run(&mut utility(&settings), &centred, 256);
    assert!(same_bits(&out.0, &centred.0) && same_bits(&out.1, &centred.1), "the centred bass was touched");
    let side_level = |hz: f64| {
        let input: (Vec<f32>, Vec<f32>) = ((0..n).map(|i| tone(hz, i)).collect(), (0..n).map(|i| -tone(hz, i)).collect());
        let out = run(&mut utility(&settings), &input, 256);
        let s: Vec<f32> = out.0.iter().zip(&out.1).map(|(a, b)| 0.5 * (a - b)).collect();
        20.0 * (crate::testkit::tone_amplitude(&s[n / 2..], hz, FS) / 0.4).log10()
    };
    let (low, corner, high) = (side_level(30.0), side_level(120.0), side_level(1_000.0));
    println!("bass mono at 120 Hz: the side at 30 Hz {low:.1} dB, at 120 Hz {corner:.2} dB, at 1 kHz {high:.3} dB");
    assert!(low < -40.0, "the side at 30 Hz is only {low:.1} dB down");
    assert!((corner + 6.02).abs() < 0.1, "a Linkwitz–Riley is -6 dB at its corner, not {corner:.2}");
    assert!(high.abs() < 0.01, "the side at 1 kHz moved {high:.3} dB");
}

/// The channels go where they are sent, and the phase turns over.
#[test]
fn channels_and_phase_do_what_they_say() {
    let input = program(3_000);
    let swap = run(&mut utility(&[(PARAM_CHANNELS, 3.0)]), &input, 256);
    assert!(same_bits(&swap.0, &input.1) && same_bits(&swap.1, &input.0));
    let left = run(&mut utility(&[(PARAM_CHANNELS, 1.0)]), &input, 256);
    assert!(same_bits(&left.0, &input.0) && same_bits(&left.1, &input.0));
    let flipped = run(&mut utility(&[(PARAM_INVERT_RIGHT, 1.0)]), &input, 256);
    assert!(same_bits(&flipped.0, &input.0));
    assert!(flipped.1.iter().zip(&input.1).all(|(a, b)| *a == -*b));
}

/// The DC filter takes an offset away.
#[test]
fn the_dc_filter_takes_an_offset_away() {
    let input = (vec![0.3f32; FS as usize], vec![-0.2f32; FS as usize]);
    let out = run(&mut utility(&[(PARAM_DC, 1.0)]), &input, 256);
    assert!(out.0[out.0.len() - 1].abs() < 1.0e-4 && out.1[out.1.len() - 1].abs() < 1.0e-4);
}

/// Every law leaves the centre exactly where it was, and the ends where
/// the law says: balance at 0 and −inf, equal power at +3 dB, linear at
/// +6 dB.
#[test]
fn every_pan_law_keeps_the_centre() {
    for law in Law::ALL {
        assert_eq!(pan_gains(0.0, law), (1.0, 1.0));
        let (l, r) = pan_gains(1.0, law);
        let near = 20.0 * r.log10();
        let expected = match law {
            Law::Balance => 0.0,
            Law::EqualPower => 3.0103,
            Law::Linear => 6.0206,
        };
        assert!((near - expected).abs() < 1.0e-3 && l.abs() < 1.0e-12, "{law:?}: {near} dB, far side {l}");
    }
}

/// **Switches cross over**: throwing the swap, the inversion and bass mono
/// every 2048 samples on a tone never steps further than the tone itself.
#[test]
fn switches_cross_over_without_a_click() {
    let n = FS as usize / 2;
    let input: (Vec<f32>, Vec<f32>) = (
        (0..n).map(|i| (0.4 * (i as f64 * 0.05).sin()) as f32).collect(),
        (0..n).map(|i| (0.4 * (i as f64 * 0.07).cos()) as f32).collect(),
    );
    let steepest = |(l, r): &(Vec<f32>, Vec<f32>)| l.windows(2).chain(r.windows(2)).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    for index in [PARAM_CHANNELS, PARAM_INVERT_LEFT, PARAM_BASS_MONO] {
        let on = if index == PARAM_CHANNELS { 3.0 } else { 1.0 };
        let switched = |pattern: &dyn Fn(usize) -> f32| {
            let mut u = utility(&[]);
            let (mut l, mut r) = (input.0.clone(), input.1.clone());
            for (b, (a, c)) in l.chunks_mut(2048).zip(r.chunks_mut(2048)).enumerate() {
                u.set_param_natural(index, pattern(b));
                u.process(a, c);
            }
            (l, r)
        };
        // Either setting's own steepest step, held: what a switch thrown
        // between them may not exceed.
        let own = steepest(&switched(&|_| 0.0)).max(steepest(&switched(&|_| on)));
        let worst = steepest(&switched(&|b| if b % 2 == 0 { 0.0 } else { on }));
        assert!(worst < own * 1.25, "switching {index} stepped {worst} against {own}");
    }
}

/// **Render = playback at any block size**, every stage moving.
#[test]
fn every_block_size_renders_the_same_bits() {
    let input = program(30_000);
    let settings = [(PARAM_GAIN, -3.0), (PARAM_PAN, 30.0), (PARAM_LAW, 1.0), (PARAM_WIDTH, 140.0), (PARAM_BASS_MONO, 1.0), (PARAM_DC, 1.0), (PARAM_INVERT_LEFT, 1.0)];
    let renders: Vec<(Vec<f32>, Vec<f32>)> = [1usize, 37, 1024].iter().map(|&b| run(&mut utility(&settings), &input, b)).collect();
    for r in &renders[1..] {
        assert!(same_bits(&r.0, &renders[0].0) && same_bits(&r.1, &renders[0].1));
    }
}
