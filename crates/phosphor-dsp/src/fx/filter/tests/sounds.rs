//! Every sound checked as a player hears it: a mix-level program through
//! each, no offset, no clipping, nothing left behind when the music stops,
//! and each one a different sound from the rest.

use super::*;

#[test]
fn every_sound_is_clean_and_its_own() {
    let input = crate::testkit::chord_program(FS);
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
        prints.push((sound.name, crate::testkit::band_print(body, FS)));
    }
    for (i, (a, pa)) in prints.iter().enumerate() {
        for (b, pb) in &prints[i + 1..] {
            let apart = pa.iter().zip(pb).map(|(x, y)| (x - y).abs()).fold(0.0f64, f64::max);
            assert!(apart > 1.0, "{a} and {b} sound alike (no band over {apart:.2} dB apart)");
        }
    }
}
