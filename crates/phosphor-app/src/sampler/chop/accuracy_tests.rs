//! How well the chop hears: precision, recall and timing of its cuts, on
//! recordings built with the truth known — a boom-bap break at four levels
//! of hiss, through each band, and a chord progression three ways — at the
//! default sensitivity, the one a player starts on.
//!
//! A cut is right when it lands within 10 ms of a true hit; each true hit
//! answers one cut at most. A cut in the recording's first millisecond is
//! left out of the count: a recording that opens on sound — hiss here —
//! opens with a cut by design, so the lead-in is a slice of its own rather
//! than lost. Printed as a table with `--nocapture`.

use phosphor_plugin::sample::SamplePcm;

use super::listen::Curve;
use super::markers::ms_to_frames;
use super::onset::DEFAULT_SENSITIVITY;
use super::testkit::{boom_bap, chords, frames_with, with_noise, Drum, Voicing, SR};
use super::Band;

/// The score of one detection.
struct Score {
    precision: f32,
    recall: f32,
    /// Mean and worst distance of a right cut from its hit, ms, signed:
    /// negative is ahead of it.
    mean_ms: f32,
    worst_ms: f32,
}

fn score(pcm: &SamplePcm, band: Band, truth: &[usize]) -> Score {
    let cuts: Vec<u64> = Curve::read(pcm, (0, pcm.frames()), band, &mut |_| true)
        .unwrap()
        .pick(pcm, DEFAULT_SENSITIVITY)
        .iter()
        .map(|m| m.frame)
        // The opening cut, snapped to the zero crossing beside frame 0.
        .filter(|&f| f > ms_to_frames(1.0, pcm.sample_rate))
        .collect();
    let near = ms_to_frames(10.0, pcm.sample_rate) as i64;
    let mut used = vec![false; truth.len()];
    let mut errors = Vec::new();
    for &cut in &cuts {
        let best = (0..truth.len())
            .filter(|&i| !used[i])
            .map(|i| (i, cut as i64 - truth[i] as i64))
            .filter(|&(_, d)| d.abs() <= near)
            .min_by_key(|&(_, d)| d.abs());
        if let Some((i, d)) = best {
            used[i] = true;
            errors.push(d as f32 * 1000.0 / pcm.sample_rate);
        }
    }
    let right = errors.len() as f32;
    Score {
        precision: if cuts.is_empty() { 1.0 } else { right / cuts.len() as f32 },
        recall: if truth.is_empty() { 1.0 } else { right / truth.len() as f32 },
        mean_ms: errors.iter().sum::<f32>() / right.max(1.0),
        worst_ms: errors.iter().copied().fold(0.0f32, |w, e| if e.abs() > w.abs() { e } else { w }),
    }
}

fn row(what: &str, s: &Score) {
    eprintln!(
        "{what:<34} precision {:>5.1}%  recall {:>5.1}%  timing mean {:+.1} ms  worst {:+.1} ms",
        s.precision * 100.0,
        s.recall * 100.0,
        s.mean_ms,
        s.worst_ms
    );
}

/// Each band hears its own drum, through hiss down to 20 dB under the
/// break, every cut ahead of its hit and never more than 5 ms.
#[test]
fn the_bands_hear_their_drums_through_hiss() {
    let (clean, hits) = boom_bap(SR);
    let big: Vec<usize> =
        hits.iter().filter(|(_, d)| d.contains(&Drum::Kick) || d.contains(&Drum::Snare)).map(|&(f, _)| f).collect();
    let cases: [(Band, Vec<usize>, &str); 4] = [
        (Band::Full, big, "everything \u{2192} kicks and snares"),
        (Band::Low, frames_with(&hits, Drum::Kick), "low \u{2192} kicks"),
        (Band::Mid, frames_with(&hits, Drum::Snare), "mid \u{2192} snares"),
        (Band::High, frames_with(&hits, Drum::Hat), "high \u{2192} hats"),
    ];
    for snr in [60.0, 40.0, 30.0, 20.0] {
        let pcm = with_noise(&clean, snr);
        for (band, truth, what) in &cases {
            let s = score(&pcm, *band, truth);
            row(&format!("{what} @ {snr:.0} dB SNR"), &s);
            // At 20 dB the hiss is as loud as a hat in the top band, and
            // one swell of it reads as one: every hit is still found.
            let precision = if snr < 30.0 { 0.85 } else { 0.99 };
            assert!(s.precision >= precision && s.recall >= 0.99, "{what} at {snr} dB");
            assert!(s.worst_ms <= 0.0 && s.worst_ms >= -5.0, "{what} at {snr} dB: {} ms", s.worst_ms);
        }
    }
}

/// The pitch listen finds every chord of a progression, held legato,
/// plucked or struck — and the level detector, for the record, does not
/// hear the legato one at all.
#[test]
fn the_pitch_listen_hears_every_chord_change() {
    for voicing in [Voicing::Legato, Voicing::Plucked, Voicing::Restruck] {
        let (pcm, changes) = chords(SR, voicing);
        let s = score(&pcm, Band::Pitch, &changes);
        row(&format!("pitch \u{2192} {voicing:?} chords"), &s);
        assert!(s.precision >= 0.99 && s.recall >= 0.99, "{voicing:?}");
        // Late by no more than a soft 5 ms attack's quiet start.
        assert!(s.worst_ms <= 2.0 && s.worst_ms >= -12.0, "{voicing:?}: {} ms", s.worst_ms);
        let noisy = with_noise(&pcm, 30.0);
        let s = score(&noisy, Band::Pitch, &changes);
        row(&format!("pitch \u{2192} {voicing:?} chords @ 30 dB"), &s);
        assert!(s.precision >= 0.99 && s.recall >= 0.99, "{voicing:?} with hiss");
    }
    let (legato, changes) = chords(SR, Voicing::Legato);
    let level = score(&legato, Band::Full, &changes);
    row("everything \u{2192} Legato chords", &level);
    assert!(level.recall < 0.5, "the level detector heard legato changes it should not hear");
}
