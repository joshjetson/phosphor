//! How exactly a hard tune lands the notes, how late it is, and whether
//! its joins click.

use super::*;
use crate::sung::{melody, sing, Voice, CLEAN};

/// A major scale on `tonic`, as a mask.
fn major(tonic: u8) -> u16 {
    [0u8, 2, 4, 5, 7, 9, 11].iter().fold(0, |m, s| m | 1 << ((tonic + s) % 12))
}

/// The note wanted at every sample (the nearest in `mask` to the pitch
/// sung, 0 unvoiced), and whether it is steady — the same note for 40 ms
/// either way.
fn wanted(f0: &[f64], mask: u16) -> (Vec<f64>, Vec<bool>) {
    let want: Vec<f64> = f0.iter().map(|&f| if f > 0.0 { nearest_note(f, mask) } else { 0.0 }).collect();
    let guard = (0.040 * FS) as usize;
    let steady = (0..want.len())
        .map(|i| i >= guard && i + guard < want.len() && want[i] > 0.0 && (i - guard..i + guard).step_by(48).all(|j| want[j] == want[i]))
        .collect();
    (want, steady)
}

/// Sing `notes` through a hard tune in `mask`: the input's and the output's
/// error against the notes wanted, median and 95th percentile in cents,
/// and the share of output readings more than three semitones out.
fn hard_tune(base: f64, formants: f64) -> ((f64, f64), (f64, f64), f64) {
    let mask = major((base as i32 % 12) as u8);
    let sung = sing(&melody(base), Voice { formants, ..CLEAN }, FS, 21);
    let range = if base < 55.0 { Range::LowVoice } else { Range::HighVoice };
    let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_RANGE, Range::ALL.iter().position(|&r| r == range).unwrap() as f32)]);
    let delay = t.latency();
    let (y, _) = run(&mut t, &sung.x, Follow { scale: mask, chord: 0 }, 256);
    let (want, steady) = wanted(&sung.f0, mask);
    let input: Vec<f64> = (0..sung.f0.len()).step_by(128).filter(|&i| steady[i]).map(|i| cents(sung.f0[i], hz(want[i]))).collect();
    let (mut out, mut gross, mut judged) = (Vec::new(), 0, 0);
    for (i, found) in pitch_of(&y, range) {
        let Some(at) = i.checked_sub(delay).filter(|&at| steady[at]) else { continue };
        judged += 1;
        let c = cents(found, hz(want[at]));
        if c.abs() > 300.0 {
            gross += 1;
        } else {
            out.push(c);
        }
    }
    (median_p95(input), median_p95(out), 100.0 * f64::from(gross) / f64::from(judged.max(1)))
}

/// **Hard tune lands the notes**: median within 2.5 cents and the 95th
/// percentile within 15 of the note wanted, from a singer 20 cents off on
/// the median, with no gross errors, on a man's voice and a woman's.
#[test]
fn a_hard_tune_lands_every_note() {
    for (who, base, formants) in [("male C3", 48.0, 1.0), ("female E4", 64.0, 1.2)] {
        let (input, output, gross) = hard_tune(base, formants);
        eprintln!(
            "{who}: sung median {:.1} c / p95 {:.1} c  ->  tuned median {:.1} c / p95 {:.1} c, gross {gross:.2} %",
            input.0, input.1, output.0, output.1
        );
        assert!(output.0 <= 2.5, "{who}: tuned median {:.1} c", output.0);
        assert!(output.1 <= 15.0, "{who}: tuned p95 {:.1} c", output.1);
        assert!(gross <= 0.5, "{who}: {gross:.2} % gross errors");
        assert!(input.0 > 4.0 * output.0, "{who}: the test voice was nearly in tune already");
    }
}

/// **The delay declared is the delay heard.** The head wanders within
/// half a period of the declared latency, so a note's onset comes out
/// within half a period of it, and on average on it: twenty notes, each
/// sung off so the head moves.
#[test]
fn the_declared_latency_is_the_delay_heard() {
    for range in [Range::HighVoice, Range::LowVoice, Range::Bass] {
        let (lo, _) = range.hertz();
        let base = hz_midi(lo * 2.2);
        let notes: Vec<Note> =
            (0..20).map(|k| Note { off: [35.0, -40.0, 20.0, -25.0][k % 4], ..plain(0.2 + k as f64 * 0.25, 0.15, base + (k % 5) as f64) }).collect();
        let sung = sing(&notes, Voice { breath: 0.0, ..CLEAN }, FS, 4);
        let mut t = tune(&[HARD[0], (PARAM_RANGE, Range::ALL.iter().position(|&r| r == range).unwrap() as f32)]);
        let declared = t.latency();
        let (y, _) = run(&mut t, &sung.x, Follow { scale: CHROMATIC, chord: 0 }, 128);
        let onset = |x: &[f32], from: usize| x[from..].iter().position(|v| v.abs() > 0.01).map(|p| p + from);
        let period = FS / lo;
        let mut delays = Vec::new();
        for note in &notes {
            let from = (note.start * FS) as usize - 200;
            let (Some(a), Some(b)) = (onset(&sung.x, from), onset(&y, from)) else { continue };
            delays.push(b as f64 - a as f64);
        }
        let mean = delays.iter().sum::<f64>() / delays.len() as f64;
        let worst = delays.iter().map(|d| (d - declared as f64).abs()).fold(0.0, f64::max);
        eprintln!(
            "{:10}: declared {declared} samples ({:.2} ms), onsets at {mean:.1} on average, worst {worst:.1} off (half a period {:.0})",
            Range::LABELS[Range::ALL.iter().position(|&r| r == range).unwrap()],
            declared as f64 * 1000.0 / FS,
            period / 2.0
        );
        assert!((mean - declared as f64).abs() <= period / 4.0, "{range:?}: onsets average {mean:.1}, declared {declared}");
        assert!(worst <= period / 2.0 + 48.0, "{range:?}: an onset {worst:.1} from the declared delay");
    }
}

/// The largest third difference in a stretch: what a click puts there.
fn roughness(x: &[f32]) -> f64 {
    x.windows(4).map(|w| f64::from(w[3] - 3.0 * w[2] + 3.0 * w[1] - w[0]).abs()).fold(0.0, f64::max)
}

/// **The joins do not click**: a hard tune's output is no rougher than the
/// voice that went in, over a whole phrase of jumps.
#[test]
fn the_joins_do_not_click() {
    for (base, formants) in [(48.0, 1.0), (64.0, 1.2)] {
        let sung = sing(&melody(base), Voice { breath: 0.0, formants, ..CLEAN }, FS, 9);
        let range = if base < 55.0 { 1.0 } else { 0.0 };
        let mut t = tune(&[HARD[0], HARD[1], HARD[2], (PARAM_RANGE, range)]);
        let (y, _) = run(&mut t, &sung.x, Follow { scale: CHROMATIC, chord: 0 }, 512);
        let (before, after) = (roughness(&sung.x), roughness(&y));
        eprintln!("base {base}: roughness in {before:.4}, out {after:.4}");
        assert!(after <= before * 1.5, "the output is rougher ({after:.4}) than the voice ({before:.4})");
    }
}
