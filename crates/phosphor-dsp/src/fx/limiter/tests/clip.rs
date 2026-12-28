//! The clip stage: louder for less, without aliasing, without moving the
//! sound in time, and without a click when it comes and goes.

use super::distortion::{audible_distortion, distortion};
use super::*;

fn clipping(style: usize, clip_db: f32) -> Limiter {
    let mut lim = limiter(FS, style, -1.0);
    lim.set_param_natural(PARAM_CLIP, clip_db);
    lim.snap();
    lim.reset();
    lim
}

/// **The clipper does not alias where it can be heard.** A 5 kHz tone
/// 12 dB over with the clipper at its most: everything under 20 kHz that is
/// not the tone or its harmonics sits under −70 dBc, where the same clip at
/// the session's rate puts its aliases at −11 dBc. Run at four times the
/// rate, its folded harmonics land at 20–24 kHz if anywhere; the table
/// prints the whole band beside the audible one, and a hard 10 kHz.
#[test]
fn the_clipper_does_not_alias() {
    let measure = |f: f64, over: f64, clip: f32| {
        let x = sine(f, lin(-1.0 + over), 5.0, 0.0, FS);
        let mut lim = clipping(0, clip);
        let out = mono_run(&mut lim, &x);
        let window = &out[3 * FS as usize..4 * FS as usize];
        (distortion(window, f, FS).1, audible_distortion(window, f, FS).1)
    };
    let mut report = Vec::new();
    for (f, over, clip) in [(1_000.0, 12.0, 6.0f32), (2_500.0, 12.0, 6.0), (5_000.0, 6.0, 6.0), (5_000.0, 12.0, 3.0), (5_000.0, 12.0, 6.0), (10_000.0, 12.0, 6.0)] {
        let (all, heard) = measure(f, over, clip);
        report.push(format!("{f} Hz {over} dB over, clip {clip}: inharmonic {heard:.1} dBc under 20 kHz ({all:.1} in all)"));
    }
    let x = sine(5_000.0, lin(11.0), 5.0, 0.0, FS);
    let knee = lin(-7.0) as f32;
    let naive: Vec<f32> = x.iter().map(|v| v.clamp(-knee, knee)).collect();
    report.push(format!("a clip at 1x: {:.1} dBc", audible_distortion(&naive[3 * FS as usize..4 * FS as usize], 5_000.0, FS).1));
    println!("{}", report.join("\n"));
    let (_, heard) = measure(5_000.0, 12.0, CLIP_MAX_DB);
    assert!(heard < -70.0, "aliases at {heard:.1} dBc\n{}", report.join("\n"));
}

/// **The clipper takes some of the work and the line still holds.** On the
/// drum loop driven 10 dB over, the clipper at 3 and 6 dB makes it louder
/// than the limiter alone, and the house meter still reads under the line.
#[test]
fn the_clipper_is_louder_and_the_line_holds() {
    let drums = drum_loop(4.0, FS);
    let top = drums.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let x: Vec<f32> = drums.iter().map(|v| v / top * lin(9.0) as f32).collect();
    let rms = |v: &[f32]| db((v.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / v.len() as f64).sqrt());
    let mut levels = Vec::new();
    for clip in [0.0, 3.0, 6.0] {
        let mut lim = clipping(0, clip);
        let out = mono_run(&mut lim, &x);
        assert!(db(house(&out, &out)) - db(f64::from(line(-1.0))) <= 0.0, "clip {clip}: over the line");
        levels.push(rms(&out[FS as usize..]));
    }
    println!("clean on the loop: clip 0 {:.2}, 3 {:.2}, 6 {:.2} dBFS rms", levels[0], levels[1], levels[2]);
    assert!(levels[1] > levels[0] + 0.3 && levels[2] > levels[1] + 0.3, "{levels:?}");
}

/// **The clipper keeps time.** Its way through carries exactly the delay
/// its dry twin does: a click comes out at the declared latency with the
/// clipper on, and a tone under its knee comes out as itself, a few
/// ten-thousandths of a decibel apart at most, with no shift in time.
#[test]
fn the_clipper_keeps_time() {
    let mut lim = clipping(0, CLIP_MAX_DB);
    let late = lim.latency();
    let mut x = vec![0.0f32; 4_000];
    x[1_000] = 0.1;
    let (mut l, mut r) = (x.clone(), x.clone());
    lim.process(&mut l, &mut r);
    let at = l.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|(i, _)| i).unwrap_or(0);
    assert_eq!(at, 1_000 + late);

    let tone = sine(1_000.0, lin(-20.0), 1.0, 0.0, FS);
    let mut lim = clipping(0, CLIP_MAX_DB);
    let out = mono_run(&mut lim, &tone);
    // Away from both ends, where the filters meet the tone's own start and
    // stop.
    let worst = out.iter().zip(&tone).take(tone.len() - 4_800).skip(4_800).map(|(a, b)| f64::from((a - b).abs())).fold(0.0, f64::max);
    assert!(worst < lin(-20.0) * 2e-4, "the clipped way differs from the dry by {worst:e}");
}

/// **Turning the clipper on or off does not click.** On a tone 6 dB over,
/// the clipper thrown on and off every quarter second: the waveform bends
/// no more sharply than the clipped tone itself does.
#[test]
fn turning_the_clipper_does_not_click() {
    let x = sine(220.0, lin(5.0), 2.0, 0.0, FS);
    let mut lim = limiter(FS, 0, -1.0);
    let late = lim.latency();
    let (mut l, mut r) = (x.clone(), x.clone());
    l.extend(std::iter::repeat_n(0.0, late));
    r.extend(std::iter::repeat_n(0.0, late));
    for (k, (a, b)) in l.chunks_mut(12_000).zip(r.chunks_mut(12_000)).enumerate() {
        lim.set_param_natural(PARAM_CLIP, if k % 2 == 1 { CLIP_MAX_DB } else { 0.0 });
        lim.process(a, b);
    }
    let out = &l[late..];
    let bend = |s: &[f32]| s.windows(3).map(|w| f64::from(w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f64::max);
    let switching = bend(&out[6_000..]);
    let mut steady = clipping(0, CLIP_MAX_DB);
    let clipped = mono_run(&mut steady, &x);
    let reference = bend(&clipped[6_000..]);
    assert!(db(switching / reference) <= 6.0, "the switch bent the tone {:.2} dB more", db(switching / reference));
}

/// **The delta takes in the clipper too**: with it on, delta and output
/// still add up to the input held back by the latency.
#[test]
fn the_delta_takes_in_the_clipper() {
    let x = noise((0.5 * FS) as usize, 3.0, 4);
    let mut out_lim = clipping(1, 3.0);
    let out = mono_run(&mut out_lim, &x);
    let mut delta_lim = clipping(1, 3.0);
    delta_lim.set_monitor(LISTEN_DELTA);
    let delta = mono_run(&mut delta_lim, &x);
    let worst = out.iter().zip(&delta).zip(&x).map(|((o, d), v)| f64::from((o + d - v).abs())).fold(0.0, f64::max);
    assert!(worst < 1e-6, "delta and output come to {worst:e} away from the input");
}
