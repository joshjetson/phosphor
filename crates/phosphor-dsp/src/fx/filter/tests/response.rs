//! What the filter does to a steady signal, and what it does when its knobs
//! jump: the defaults pass the band, each type is the curve the panel
//! draws, a jumping cutoff never clicks, and a half mix does not comb.

use super::*;
use crate::testkit::tone_amplitude;

/// The steady level of a sine at `hz` through `f`, in dB against its input.
fn gain_db(settings: &[(usize, f32)], hz: f64) -> f64 {
    let mut f = filter(settings);
    let n = FS as usize / 2;
    let out = render(&mut f, &sine(hz, 0.01, n), 512);
    db(tone_amplitude(&out[n / 2..], hz, FS) / 0.01)
}

/// The largest step from one sample to the next.
fn worst_step(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max)
}

/// A tone through a filter whose control `index` is set to `before`, then
/// moved to `after` at the start of each odd block of `block`: the output.
fn switched(settings: &[(usize, f32)], index: usize, (before, after): (f32, f32), block: usize) -> Vec<f32> {
    let tone = sine(220.0, 0.5, FS as usize);
    let mut f = filter(settings);
    let mut out = Vec::new();
    for (b, chunk) in tone.chunks(block).enumerate() {
        f.set_param_natural(index, if b % 2 == 0 { before } else { after });
        let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
        f.process(&mut l, &mut r, &TransportInfo::default(), None);
        out.extend_from_slice(&l);
    }
    out
}

/// The same filter held at one setting: what its own output's steepest
/// step is.
fn held(settings: &[(usize, f32)], index: usize, value: f32) -> f32 {
    let out = switched(settings, index, (value, value), FS as usize);
    worst_step(&out[FS as usize / 4..])
}

/// **The defaults are open**: flat to within a tenth of a decibel across
/// the band a mix lives in, and down less than a decibel at 16 kHz, where
/// the halfband and the 20 kHz corner start to tell.
#[test]
fn the_defaults_leave_the_band_alone() {
    for (hz, most) in [(40.0, 0.1), (200.0, 0.1), (1_000.0, 0.1), (5_000.0, 0.1), (10_000.0, 0.3), (16_000.0, 1.0)] {
        let g = gain_db(&[], hz);
        println!("default filter at {hz:>6} Hz: {g:+.3} dB");
        assert!(g.abs() < most, "{hz} Hz is {g:+.3} dB");
    }
}

/// Each type, small-signal, is the response the panel draws
/// ([`response_db`]), within half a decibel from 50 Hz to 10 kHz — with
/// resonance in, since that is what is drawn most.
#[test]
fn each_type_is_the_curve_the_panel_draws() {
    for &kind in &TYPES {
        for res in [0.0f32, 50.0] {
            let settings = [(PARAM_TYPE, type_index(kind)), (PARAM_CUTOFF, 1_000.0), (PARAM_RESONANCE, res)];
            for hz in [50.0, 300.0, 800.0, 1_000.0, 1_300.0, 3_000.0, 10_000.0] {
                let heard = gain_db(&settings, hz);
                let drawn = response_db(kind, 1_000.0, f64::from(res) / 100.0, hz, 2.0 * FS);
                // Deep in a stopband both are far down; only their being
                // far down is compared.
                if drawn < -50.0 {
                    assert!(heard < -40.0, "{kind:?} res {res} at {hz}: {heard:.1} dB, drawn {drawn:.1}");
                    continue;
                }
                assert!((heard - drawn).abs() < 0.5, "{kind:?} res {res} at {hz}: {heard:.2} dB, drawn {drawn:.2}");
            }
        }
    }
}

/// **No zipper, no click.** The cutoff jumping four octaves every 2048
/// samples, as a stepped automation lane would ask, under a resonant
/// low-pass: the output's largest step from one sample to the next stays
/// within the steeper of the two settings' own, because the corner glides
/// there sample by sample.
#[test]
fn a_jumping_cutoff_glides_rather_than_clicks() {
    let settings = [(PARAM_RESONANCE, 60.0)];
    let own = held(&settings, PARAM_CUTOFF, 500.0).max(held(&settings, PARAM_CUTOFF, 8_000.0));
    let out = switched(&settings, PARAM_CUTOFF, (500.0, 8_000.0), 2048);
    let worst = worst_step(&out[2048..]);
    println!("jumping cutoff: worst step {worst:.4} against the settings' own {own:.4}");
    assert!(worst < own * 1.25, "the cutoff stepped: {worst} against {own}");
}

/// A change of type crosses over: switching between a resonant low-pass
/// and a high-pass every 4096 samples never steps further than either type
/// does on its own.
#[test]
fn a_change_of_type_crosses_over() {
    let settings = [(PARAM_CUTOFF, 300.0), (PARAM_RESONANCE, 40.0)];
    let (lp, hp) = (type_index(Kind::Lp24), type_index(Kind::Hp24));
    let own = held(&settings, PARAM_TYPE, lp).max(held(&settings, PARAM_TYPE, hp));
    let out = switched(&settings, PARAM_TYPE, (lp, hp), 4096);
    let worst = worst_step(&out[4096..]);
    println!("type changes: worst step {worst:.4} against the types' own {own:.4}");
    assert!(worst < own * 1.25, "the type change stepped by {worst} against {own}");
}

/// **Render = playback at any block size**: every sound, the LFO playing
/// against the song and the follower moving, renders to the same bits in
/// blocks of 1, 37 and 1024.
#[test]
fn every_block_size_renders_the_same_bits() {
    let input: Vec<f32> = (0..FS as usize / 2).map(|i| (0.6 * crate::noise::white_noise(i as u64 * 7 + 3)) as f32).collect();
    for (index, sound) in SOUNDS.iter().enumerate() {
        let mut params = default_natural_params();
        recall(index, &mut params);
        let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
        let renders: Vec<Vec<f32>> = [1usize, 37, 1024]
            .iter()
            .map(|&block| render_at(&mut filter(&settings), &input, block, |at| playing(123.0, at), None))
            .collect();
        for r in &renders[1..] {
            assert!(r.iter().zip(&renders[0]).all(|(a, b)| a.to_bits() == b.to_bits()), "{} differs by block size", sound.name);
        }
    }
}

/// **A half mix is in time with itself**: the dry side runs through the
/// same halfbands, so a half mix of the open filter is exactly the blend
/// of the dry and the open low-pass's own response — a bare dry against
/// the 2× path would notch near 10 kHz instead.
#[test]
fn a_half_mix_is_the_blend_of_its_two_halves() {
    let rate = 2.0 * FS;
    let g = (std::f64::consts::PI * f64::from(CUTOFF_MAX_HZ) / rate).tan();
    let (k1, k2) = (1.0 / Kind::Lp24.flat_q(), 1.0 / crate::wavetable::filter::BUTTERWORTH_4.0);
    let low = (1.0, 0.0, 0.0);
    for hz in [1_000.0, 5_000.0, 10_000.0, 14_000.0] {
        let (a, b) = (crate::synth::svf_response(hz, g, k1, low, rate), crate::synth::svf_response(hz, g, k2, low, rate));
        let lp = (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
        let blend = db(((0.5 + 0.5 * lp.0).powi(2) + (0.5 * lp.1).powi(2)).sqrt());
        let heard = gain_db(&[(PARAM_MIX, 50.0)], hz);
        println!("half mix, open, at {hz:>6} Hz: {heard:+.3} dB, the blend {blend:+.3} dB");
        assert!((heard - blend).abs() < 0.05, "{hz}: {heard:+.3} dB against {blend:+.3}");
    }
}
