//! Every sound checked as a player hears it: a mix-level program through
//! each, no offset, no clipping, nothing left behind when the music stops,
//! and each one a different sound from the rest.

use super::*;

/// Two seconds of a program a filter is put on: a chord of saws and a
/// little noise, at a mix level (−12 dBFS peaks or so), then a second of
/// silence.
fn program() -> Vec<f32> {
    let n = 3 * FS as usize;
    (0..n)
        .map(|i| {
            if i >= 2 * FS as usize {
                return 0.0;
            }
            let t = i as f64 / FS;
            let saw = |hz: f64| 2.0 * (hz * t).fract() - 1.0;
            let chord = (saw(110.0) + saw(164.8) + saw(220.0) + saw(277.2)) / 4.0;
            (0.22 * chord + 0.02 * crate::noise::white_noise(i as u64)) as f32
        })
        .collect()
}

/// The loudness of a stretch, a few bands of it: what tells two sounds
/// apart.
fn fingerprint(x: &[f32]) -> [f64; 4] {
    [150.0, 600.0, 2_400.0, 8_000.0].map(|hz| db(crate::testkit::tone_amplitude(x, hz, FS) + 1.0e-9))
}

#[test]
fn every_sound_is_clean_and_its_own() {
    let input = program();
    let playing_part = 2 * FS as usize;
    let mut prints: Vec<(&str, [f64; 4])> = Vec::new();
    for (index, sound) in SOUNDS.iter().enumerate() {
        let mut params = default_natural_params();
        recall(index, &mut params);
        let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
        let out = render_at(&mut filter(&settings), &input, 256, |at| playing(120.0, at), None);
        let body = &out[FS as usize / 2..playing_part];
        let mean = body.iter().map(|&x| f64::from(x)).sum::<f64>() / body.len() as f64;
        let peak = crate::testkit::peak(body);
        let tail = crate::testkit::peak(&out[out.len() - FS as usize / 4..]);
        println!("{:>12}: peak {:+.1} dBFS, offset {mean:+.1e}, tail {:.1} dBFS", sound.name, db(peak), db(tail));
        assert!(mean.abs() < 1.0e-3, "{} carries an offset of {mean}", sound.name);
        assert!(peak < 0.9, "{} reaches {peak}", sound.name);
        assert!(tail < 1.0e-4, "{} is still sounding {} dBFS after the music stopped", sound.name, db(tail));
        prints.push((sound.name, fingerprint(body)));
    }
    for (i, (a, pa)) in prints.iter().enumerate() {
        for (b, pb) in &prints[i + 1..] {
            let apart = pa.iter().zip(pb).map(|(x, y)| (x - y).abs()).fold(0.0f64, f64::max);
            assert!(apart > 1.0, "{a} and {b} sound alike (no band over {apart:.2} dB apart)");
        }
    }
}
