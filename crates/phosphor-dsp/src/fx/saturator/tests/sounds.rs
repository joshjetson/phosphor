//! Every sound checked as a player hears it: a mix-level program through
//! each, no offset, no clipping, silence when the music stops, about as
//! loud as it went in, and each one a different sound from the rest.

use super::*;
use crate::testkit::{band_print, chord_program, peak, rms};

/// What tells two saturations apart: where the program's loudness sits
/// across the band, and what a plain 220 Hz tone at −12 dBFS gains — its
/// second, third and fifth harmonics against it.
fn print(settings: &[(usize, f32)], body: &[f32]) -> [f64; 7] {
    let tone = render(&mut saturator(settings), &sine(220.0, MATCH_PEAK, FS as usize), 512);
    let tone = &tone[FS as usize / 2..];
    let level = |hz: f64| crate::testkit::tone_amplitude(tone, hz, FS);
    let harmonic = |n: f64| db(level(n * 220.0) / level(220.0) + 1.0e-9);
    let [a, b, c, d] = band_print(body, FS);
    [a, b, c, d, harmonic(2.0), harmonic(3.0), harmonic(5.0)]
}

#[test]
fn every_sound_is_clean_level_and_its_own() {
    let input = chord_program(FS);
    let playing = 2 * FS as usize;
    let level_in = rms(&input[FS as usize / 2..playing]);
    let mut prints: Vec<(&str, [f64; 7])> = Vec::new();
    for (index, sound) in SOUNDS.iter().enumerate() {
        let mut params = default_natural_params();
        recall(index, &mut params);
        let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
        let out = render(&mut saturator(&settings), &input, 256);
        let body = &out[FS as usize / 2..playing];
        let (level, top) = (db(rms(body) / level_in), peak(body));
        let offset = body.iter().map(|&v| f64::from(v)).sum::<f64>() / body.len() as f64;
        let tail = peak(&out[out.len() - FS as usize / 4..]);
        println!("{:>14}: {level:+.1} dB against the input, peak {:+.1} dBFS, offset {offset:+.1e}", sound.name, db(top));
        assert!(offset.abs() < 1.0e-3, "{} carries an offset of {offset}", sound.name);
        assert!(top < 0.9, "{} reaches {top}", sound.name);
        assert!(level.abs() < 4.0, "{} is {level:+.1} dB from the input's loudness", sound.name);
        assert!(tail < 1.0e-4, "{} is still sounding after the music stopped", sound.name);
        prints.push((sound.name, print(&settings, body)));
    }
    for (i, (a, pa)) in prints.iter().enumerate() {
        for (b, pb) in &prints[i + 1..] {
            let apart = pa.iter().zip(pb).map(|(x, y)| (x - y).abs()).fold(0.0f64, f64::max);
            assert!(apart > 0.5, "{a} and {b} sound alike (no band over {apart:.2} dB apart)");
        }
    }
}
