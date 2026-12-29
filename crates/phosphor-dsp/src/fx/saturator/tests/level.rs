//! Level, offset and time: the automatic gain keeps the loudness while the
//! drive changes the colour, nothing leaves with an offset, a half mix is
//! in time with itself, and blocks of any size render the same bits.

use super::*;
use crate::testkit::{rms, tone_amplitude};

/// **Louder is not what the drive does.** A −12 dBFS tone comes out within
/// a decibel and a half of its own level at every drive from 0 to 36 dB,
/// in every mode, with the automatic gain on (the default).
#[test]
fn the_automatic_gain_keeps_the_loudness() {
    let input = sine(997.0, MATCH_PEAK, FS as usize / 2);
    let level_in = rms(&input[4_800..]);
    for mode in Mode::ALL {
        let mut worst = 0.0f64;
        for drive in [0.0f32, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0] {
            let out = render(&mut saturator(&[(PARAM_MODE, mode_index(mode)), (PARAM_DRIVE, drive)]), &input, 512);
            let change = db(rms(&out[4_800..]) / level_in);
            worst = worst.max(change.abs());
        }
        println!("{mode:?}: the loudness moves at most {worst:.2} dB from 0 to 36 dB of drive");
        assert!(worst < 1.5, "{mode:?} moves {worst:.2} dB");
    }
}

/// A drum loop at 120 BPM: a kick on every beat (a 55 Hz body falling
/// off over 120 ms, a click on its front) and a hat between them.
fn drums(seconds: f64) -> Vec<f32> {
    let beat = (FS * 0.5) as usize;
    (0..(seconds * FS) as usize)
        .map(|i| {
            let t = (i % beat) as f64 / FS;
            let kick = 0.9 * (-t / 0.12).exp() * (TAU * 55.0 * t).sin() + 0.3 * (-t / 0.003).exp();
            let h = ((i + beat / 2) % beat) as f64 / FS;
            let hat = 0.15 * (-h / 0.02).exp() * crate::noise::white_noise(i as u64 * 5 + 2);
            (kick + hat) as f32
        })
        .collect()
}

/// **The automatic gain does not pump a drum loop.** Driven 24 dB, the
/// music's matching moves less than a decibel from the second second on,
/// in every mode; followed straight, the two mean squares' ratio swung it
/// 3.4 dB with every kick.
#[test]
fn the_automatic_gain_does_not_pump_drums() {
    let input = drums(4.0);
    for mode in Mode::ALL {
        let mut s = saturator(&[(PARAM_MODE, mode_index(mode)), (PARAM_DRIVE, 24.0)]);
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        for (b, chunk) in input.chunks(32).enumerate() {
            let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
            s.process(&mut l, &mut r);
            if b * 32 >= 2 * FS as usize {
                let g = db(s.matching.gain);
                (low, high) = (low.min(g), high.max(g));
            }
        }
        println!("{mode:?}: the matching swings {:.2} dB across a beat ({low:+.2} to {high:+.2})", high - low);
        assert!(high - low < 1.0,"{mode:?} pumps {:.2} dB", high - low);
    }
}

/// Off, the drive is louder: what the switch is there to show.
#[test]
fn without_it_the_drive_is_louder() {
    let input = sine(997.0, MATCH_PEAK, FS as usize / 2);
    let level = |drive: f32| rms(&render(&mut saturator(&[(PARAM_AUTO, 0.0), (PARAM_DRIVE, drive)]), &input, 512)[4_800..]);
    assert!(db(level(24.0) / level(0.0)) > 6.0);
}

/// **No offset leaves**: the bias pushes the tube hard off centre, and the
/// DC blocker takes it back out.
#[test]
fn the_bias_leaves_no_offset() {
    let input = sine(220.0, 0.5, 2 * FS as usize);
    for mode in Mode::ALL {
        let out = render(&mut saturator(&[(PARAM_MODE, mode_index(mode)), (PARAM_DRIVE, 18.0), (PARAM_BIAS, 100.0)]), &input, 512);
        let tail = &out[FS as usize..];
        let mean = tail.iter().map(|&v| f64::from(v)).sum::<f64>() / tail.len() as f64;
        assert!(mean.abs() < 1.0e-3, "{mode:?} leaves an offset of {mean}");
    }
}

/// **A half mix is in time with itself**: in the curve's quiet, straight
/// middle the wet is the dry, so a half mix is exactly as loud as either at
/// every frequency — a bare dry against the 2× path would notch.
#[test]
fn a_half_mix_does_not_comb() {
    for hz in [1_000.0, 5_000.0, 10_000.0, 15_000.0] {
        let input = sine(hz, 0.001, FS as usize / 2);
        let level = |mix: f32| {
            let out = render(&mut saturator(&[(PARAM_MODE, mode_index(Mode::Tape)), (PARAM_DRIVE, 0.0), (PARAM_MIX, mix)]), &input, 512);
            tone_amplitude(&out[FS as usize / 4..], hz, FS)
        };
        // The automatic gain lifts the quiet wet a hair (+0.04 dB): a half
        // mix lands between the two, never under both as a comb would.
        let (dry, half, wet) = (level(0.0), level(50.0), level(100.0));
        println!("at {hz:>6} Hz: half mix {:+.4} dB, all wet {:+.4} dB against the dry", db(half / dry), db(wet / dry));
        assert!(half >= dry.min(wet) * 0.999 && half <= dry.max(wet) * 1.001, "{hz}: the half mix combs");
    }
}

/// **Render = playback at any block size**: every sound renders the same
/// bits in blocks of 1, 37 and 1024.
#[test]
fn every_block_size_renders_the_same_bits() {
    let input: Vec<f32> = (0..FS as usize / 4).map(|i| (0.5 * crate::noise::white_noise(i as u64 * 3 + 1)) as f32).collect();
    for (index, sound) in SOUNDS.iter().enumerate() {
        let mut params = default_natural_params();
        recall(index, &mut params);
        let settings: Vec<(usize, f32)> = params.iter().copied().enumerate().collect();
        let renders: Vec<Vec<f32>> = [1usize, 37, 1024].iter().map(|&b| render(&mut saturator(&settings), &input, b)).collect();
        for r in &renders[1..] {
            assert!(r.iter().zip(&renders[0]).all(|(a, b)| a.to_bits() == b.to_bits()), "{} differs by block size", sound.name);
        }
    }
}

/// A change of mode crosses over: switching tape and fuzz every 4096
/// samples never steps further than either does on its own.
#[test]
fn a_change_of_mode_crosses_over() {
    let tone = sine(220.0, 0.5, FS as usize);
    let worst_step = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let run = |a: Mode, b: Mode| {
        let mut s = saturator(&[(PARAM_DRIVE, 18.0)]);
        let mut out = Vec::new();
        for (n, chunk) in tone.chunks(4096).enumerate() {
            s.set_param_natural(PARAM_MODE, mode_index(if n % 2 == 0 { a } else { b }));
            let (mut l, mut r) = (chunk.to_vec(), chunk.to_vec());
            s.process(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        worst_step(&out[4096..])
    };
    let own = run(Mode::Tape, Mode::Tape).max(run(Mode::Fuzz, Mode::Fuzz));
    let switched = run(Mode::Tape, Mode::Fuzz);
    assert!(switched < own * 1.25, "a mode change stepped {switched} against {own}");
}
