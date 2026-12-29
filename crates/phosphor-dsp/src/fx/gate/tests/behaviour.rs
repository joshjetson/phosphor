//! The gate as a player meets it: a decaying bass note crosses the
//! threshold once, opening on a tone clicks nothing, the key decides, the
//! range holds, listening plays the key, a bypass keeps the lookahead, and
//! blocks of any size render the same bits.

use super::*;

/// **No chatter**: a 40 Hz note decaying through the threshold over two
/// seconds opens once and closes once — with no hold at all, the window
/// alone keeping a half cycle's dip from shutting it.
#[test]
fn a_decaying_bass_note_crosses_once() {
    let n = ms(2_500.0);
    let input: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / FS;
            (0.5 * (-t * 3.0).exp() * (std::f64::consts::TAU * 40.0 * t).sin()) as f32
        })
        .collect();
    let mut g = gate(&[(PARAM_HOLD, 0.0), (PARAM_THRESHOLD, -30.0)]);
    let mut changes = 0;
    let mut was = false;
    for chunk in input.chunks(1) {
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        g.process(&mut l, &mut r, None);
        let open = g.reading().open;
        changes += usize::from(open != was);
        was = open;
    }
    assert_eq!(changes, 2, "the gate changed state {changes} times on one note");
}

/// **Opening clicks nothing**: a gate opening on a 1 kHz tone mid-cycle
/// steps no further from one sample to the next than the tone does.
#[test]
fn opening_on_a_tone_clicks_nothing() {
    let n = ms(100.0);
    let tone = sine(1_000.0, 0.5, n);
    let input: Vec<f32> = tone.iter().enumerate().map(|(i, &v)| if i < ms(30.0) + 7 { v * 1.0e-4 } else { v }).collect();
    let out = render(&mut gate(&[]), &input, 64, None);
    let natural = tone.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let worst = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    println!("opening: worst step {worst:.4} against the tone's {natural:.4}");
    assert!(worst <= natural * 1.05, "the gate clicked open: {worst} against {natural}");
}

/// **The key decides**: a loud track keyed by silence stays shut; a quiet
/// track keyed by a loud one opens.
#[test]
fn the_key_decides() {
    let n = ms(300.0);
    let loud = vec![0.5f32; n];
    let quiet = vec![1.0e-3f32; n];
    let silent = vec![0.0f32; n];
    let shut = render(&mut gate(&[]), &loud, 64, Some(&silent));
    let opened = render(&mut gate(&[]), &quiet, 64, Some(&loud));
    assert_eq!(shut[n - 1], 0.0, "a silent key let the track through");
    assert_eq!(opened[n - 1], 1.0e-3, "a loud key did not open it");
}

/// **The range holds**: an expander at −15 dB leaves the quiet part
/// exactly 15 dB down, not shut.
#[test]
fn the_range_is_how_far_it_closes() {
    let input = vec![1.0e-3f32; ms(500.0)];
    let out = render(&mut gate(&[(PARAM_RANGE, -15.0)]), &input, 64, None);
    let down = 20.0 * (f64::from(out[out.len() - 1]) / 1.0e-3).log10();
    assert!((down + 15.0).abs() < 1.0e-3, "closed to {down} dB");
}

/// **Listening plays the key through its filter**: a high-passed key
/// heard on its own, the track gone.
#[test]
fn listening_plays_the_filtered_key() {
    let n = ms(500.0);
    let track = sine(1_000.0, 0.5, n);
    let key: Vec<f32> = (0..n).map(|i| (0.5 * (std::f64::consts::TAU * 50.0 * i as f64 / FS).sin() + 0.2 * (std::f64::consts::TAU * 5_000.0 * i as f64 / FS).sin()) as f32).collect();
    let mut g = gate(&[(PARAM_HIGH_PASS, 1_000.0)]);
    g.set_listening(true);
    let out = render(&mut g, &track, 64, Some(&key));
    let tail = &out[n / 2..];
    let level = |hz: f64| crate::testkit::tone_amplitude(tail, hz, FS);
    println!("listening: 50 Hz {:.4}, 1 kHz {:.4}, 5 kHz {:.4}", level(50.0), level(1_000.0), level(5_000.0));
    assert!(level(5_000.0) > 0.19 && level(50.0) < 0.01 && level(1_000.0) < 1.0e-3);
}

/// **A bypassed gate keeps its lookahead**: once the switch lands, what
/// comes out is the input held back by exactly the lookahead, to the bit.
#[test]
fn a_bypassed_gate_keeps_its_delay() {
    let ahead = LOOKAHEADS_MS.iter().position(|&m| m == 2.0).unwrap() as f32;
    let mut g = gate(&[(PARAM_LOOKAHEAD, ahead)]);
    g.set_bypassed(true);
    let input: Vec<f32> = (0..ms(200.0)).map(|i| (0.3 * crate::noise::white_noise(i as u64)) as f32).collect();
    let out = render(&mut g, &input, 64, None);
    let late = ms(2.0);
    for i in ms(20.0)..input.len() {
        assert_eq!(out[i].to_bits(), input[i - late].to_bits(), "sample {i}");
    }
}

/// **Render = playback at any block size**: every sound renders the same
/// bits in blocks of 1, 37 and 1024.
#[test]
fn every_block_size_renders_the_same_bits() {
    let input: Vec<f32> = (0..ms(400.0))
        .map(|i| {
            let burst = if (i / ms(60.0)).is_multiple_of(2) { 0.6 } else { 0.002 };
            (burst * crate::noise::white_noise(i as u64 * 5 + 2)) as f32
        })
        .collect();
    for (index, sound) in SOUNDS.iter().enumerate() {
        let mut params = default_natural_params();
        recall(index, &mut params);
        let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
        let renders: Vec<Vec<f32>> = [1usize, 37, 1024].iter().map(|&b| render(&mut gate(&settings), &input, b, None)).collect();
        for r in &renders[1..] {
            assert!(r.iter().zip(&renders[0]).all(|(a, b)| a.to_bits() == b.to_bits()), "{} differs by block size", sound.name);
        }
    }
}
