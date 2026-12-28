//! Test 15: every sound, measured the way a player listens — no offset, no
//! click when it is recalled, no tone that is not the music's, no clip on
//! a chord, and each one its own.

use phosphor_plugin::TransportInfo;

use super::super::*;
use super::stereo::{processor, run};
use super::*;
use crate::testkit::{dc_db, peak, rms};

const HOST: f64 = 48_000.0;

/// A four-note chord, each note 12 dB under full scale, with a little of
/// every harmonic a real instrument has.
fn chord(i: usize) -> f64 {
    [261.63, 329.63, 392.0, 493.88]
        .iter()
        .map(|&hz| {
            let t = TAU * hz * i as f64 / HOST;
            0.25 * (t.sin() + 0.3 * (2.0 * t).sin() + 0.1 * (3.0 * t).sin()) / 1.4
        })
        .sum()
}

/// Sound `index` as a processor, recalled the way the panel recalls it.
fn sound(index: usize) -> TimeProcessor {
    let mut params = default_natural_params().to_vec();
    recall(index, &mut params);
    let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
    processor(HOST, &settings)
}

/// Every sound on a chord: no offset (60 dB under the signal), no clip,
/// and a level within 8 dB of the chord's — nothing vanishes, nothing
/// jumps out. (A half mix of a dry and a delayed copy that are no longer
/// in step sums 3 dB under either, by the house's linear mix law.)
#[test]
fn every_sound_is_clean_on_a_chord() {
    let n = 2 * HOST as usize;
    let dry = rms(&(0..n).map(|i| chord(i) as f32).collect::<Vec<_>>()[n / 2..]);
    let mut faults = Vec::new();
    for (index, s) in SOUNDS.iter().enumerate() {
        let (left, right) = run(&mut sound(index), chord, n, 512);
        for out in [&left, &right] {
            let tail = &out[n / 2..];
            let (dc, loudest, level) = (dc_db(tail), peak(out), db(rms(tail) / dry));
            println!("{:>15}: dc {dc:6.1} dB, peak {loudest:.3}, level {level:+.2} dB", s.name);
            if dc >= -60.0 || loudest >= 1.0 || level.abs() >= 8.0 {
                faults.push(s.name);
            }
        }
    }
    assert!(faults.is_empty(), "offset, clip or level out of line: {faults:?}");
}

/// Recalling a sound mid-chord — every sound from every other — makes no
/// click: the biggest step from one sample to the next in the 100 ms after
/// the recall stays within twice the biggest the chord makes on its own.
#[test]
fn recalling_a_sound_never_clicks() {
    let block = 480;
    let chord_step = (1..HOST as usize).map(|i| (chord(i) - chord(i - 1)).abs()).fold(0.0, f64::max);
    let mut worst = (0.0f64, "", "");
    for from in 0..SOUNDS.len() {
        let mut tp = sound(from);
        let n = HOST as usize / 2;
        let _ = run(&mut tp, chord, n, block);
        for (index, value) in {
            let mut p = default_natural_params().to_vec();
            recall((from + 1) % SOUNDS.len(), &mut p);
            p
        }
        .iter()
        .enumerate()
        {
            tp.set_param_natural(index, *value);
        }
        let mut left: Vec<f32> = (n..n + (0.1 * HOST) as usize).map(|i| chord(i) as f32).collect();
        let mut right = left.clone();
        for (l, r) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
            tp.process(l, r, &TransportInfo::default());
        }
        let step = left.windows(2).chain(right.windows(2)).map(|w| f64::from((w[1] - w[0]).abs())).fold(0.0, f64::max);
        if step > worst.0 {
            worst = (step, SOUNDS[from].name, SOUNDS[(from + 1) % SOUNDS.len()].name);
        }
    }
    println!("worst step on a recall {:.4} ({} → {}), the chord's own {chord_step:.4}", worst.0, worst.1, worst.2);
    assert!(worst.0 <= 2.0 * chord_step);
}

/// No tone that is not the music's: on a steady 1 kHz tone, every sound
/// keeps what lies away from the tone's harmonics — beyond the farthest any
/// sweep bends the pitch — 50 dB under the signal, and nothing above 20 kHz
/// at all past −80 dB, where a leaked clock would sit.
#[test]
fn no_sound_adds_a_stray_tone() {
    use rustfft::num_complex::Complex;
    let n = 1 << 16;
    let settle = HOST as usize / 2;
    for (index, s) in SOUNDS.iter().enumerate() {
        let (out, _) = run(&mut sound(index), |i| 0.3 * (TAU * 1_000.0 * i as f64 / HOST).sin(), settle + n, 512);
        let mut buffer: Vec<Complex<f64>> = out[settle..].iter().enumerate().map(|(i, &v)| {
            let w = 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos();
            Complex::new(f64::from(v) * w, 0.0)
        }).collect();
        rustfft::FftPlanner::new().plan_fft_forward(n).process(&mut buffer);
        let bin_hz = HOST / n as f64;
        let (mut total, mut stray, mut ultrasonic) = (0.0, 0.0, 0.0);
        for (bin, value) in buffer.iter().enumerate().take(n / 2).skip(4) {
            let (hz, power) = (bin as f64 * bin_hz, value.norm_sqr());
            total += power;
            let harmonic = (hz / 1_000.0).round().max(1.0) * 1_000.0;
            if hz > 20_000.0 {
                ultrasonic += power;
            } else if (hz - harmonic).abs() > 0.1 * harmonic + 20.0 {
                stray += power;
            }
        }
        let (stray_db, high_db) = (10.0 * (stray / total).log10(), 10.0 * (ultrasonic / total).log10());
        println!("{:>15}: stray {stray_db:6.1} dBc, above 20 kHz {high_db:6.1} dBc", s.name);
        assert!(stray_db < -50.0, "{} adds a stray tone: {stray_db}", s.name);
        assert!(high_db < -80.0, "{} leaks above the band: {high_db}", s.name);
    }
}

/// Every sound is its own: on the same chord, each pair of sounds differs
/// by more than 20 dB under the signal, and the `sound` row reaches every
/// one and names it.
#[test]
fn every_sound_is_distinct_and_reachable() {
    let n = HOST as usize;
    let outputs: Vec<Vec<f32>> = (0..SOUNDS.len()).map(|i| run(&mut sound(i), chord, n, 512).0[n / 2..].to_vec()).collect();
    for a in 0..SOUNDS.len() {
        for b in a + 1..SOUNDS.len() {
            let difference: Vec<f32> = outputs[a].iter().zip(&outputs[b]).map(|(x, y)| x - y).collect();
            let gap = db(rms(&difference) / rms(&outputs[a]));
            assert!(gap > -20.0, "{} and {} sound alike: {gap} dB", SOUNDS[a].name, SOUNDS[b].name);
        }
    }
    let row = natural_param(PARAM_SOUND).unwrap();
    assert_eq!(row.max as usize, SOUNDS.len() - 1);
    for (index, s) in SOUNDS.iter().enumerate() {
        assert_eq!(label(PARAM_SOUND, index as f32), Some(s.name));
        let mut params = default_natural_params().to_vec();
        recall(index, &mut params);
        assert!(matches_sound(&params), "{} does not read as itself", s.name);
    }
    assert!(matches_sound(&default_natural_params()), "the default is not the first sound");
}
