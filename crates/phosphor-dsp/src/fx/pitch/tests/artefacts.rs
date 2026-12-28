//! Tests 2 and 3: what the splices leave behind — energy away from every
//! wanted partial (the warble meter), against the ideal through the same
//! meter, and what becomes of a click.

use super::meter::{off_band_db, power, N};
use super::*;

/// The signals the warble is measured on, each a set of partials.
const SIGNALS: [(&str, &[f64]); 4] = [
    ("sine 82", &[82.41]),
    ("sine 440", &[440.0]),
    ("chord C-E-G", &[261.63, 329.63, 392.0]),
    ("bass + chord", &[65.41, 261.63, 329.63, 392.0]),
];

/// The shifts the warble is measured at.
const SHIFTS: [f32; 5] = [-12.0, -3.0, 2.0, 5.0, 12.0];

fn partials(freqs: &[f64], frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| (freqs.iter().map(|f| (TAU * f * i as f64 / FS).sin()).sum::<f64>() * 0.25 / freqs.len() as f64) as f32)
        .collect()
}

/// The off-band energy of `mode` on every signal at every shift, with the
/// ideal's beside it: `(signal, shift, measured, ideal)`.
pub(super) fn warble(mode: Mode, settings: &[(usize, f32)]) -> Vec<(&'static str, f32, f64, f64)> {
    let index = Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32;
    let mut rows = Vec::new();
    for (name, freqs) in SIGNALS {
        for semi in SHIFTS {
            let mut all = vec![(PARAM_MODE, index), (PARAM_SEMI, semi)];
            all.extend_from_slice(settings);
            let mut p = shifter(FS, &all);
            let frames = p.latency() + N + FS as usize / 2;
            let y = mono(&mut p, &partials(freqs, frames), 512);
            let ratio = (f64::from(semi) / 12.0).exp2();
            let wanted: Vec<f64> = freqs.iter().map(|f| f * ratio).collect();
            let measured = off_band_db(&power(&y), &wanted, FS);
            let ideal = off_band_db(&power(&partials(&wanted, N)), &wanted, FS);
            println!("{mode:?} {name:>13} {semi:+5.0} st: off-band {measured:6.1} dB (ideal {ideal:6.1})");
            rows.push((name, semi, measured, ideal));
        }
    }
    rows
}

/// **Tape's splices are joined where the waveform matches**: on a chord
/// and on a bass under a chord, at every shift, what lands away from the
/// wanted notes stays 30 dB under them; on a lone sine, within 3 dB of what
/// a perfect shift reads on the same meter.
#[test]
fn tape_keeps_its_splices_quiet() {
    for (name, semi, measured, ideal) in warble(Mode::Tape, &[]) {
        if name.starts_with("sine") {
            assert!(measured <= ideal + 3.0, "tape {name} {semi:+}: {measured:.1} dB against the ideal {ideal:.1}");
        } else {
            assert!(measured <= -30.0, "tape {name} {semi:+}: {measured:.1} dB off-band");
        }
    }
}

/// Frames between clicks: a little under a quarter second, and no whole
/// number of hops, so the clicks fall at every place in a grain.
const CLICK_GAP: usize = 11_383;

/// What became of a train of clicks: where their energy sits against the
/// declared delay on average and at worst (ms), how much of it comes more
/// than a millisecond early (dB), and the quietest and loudest a click
/// comes out against the click itself (dB).
#[derive(Debug)]
pub(super) struct Clicks {
    pub(super) centre_ms: f64,
    pub(super) worst_ms: f64,
    pub(super) early_db: f64,
    pub(super) level_db: (f64, f64),
}

/// **Test 3.** A splice engine reads each instant in more than one grain
/// when it shifts, so a click is heard as copies either side of its place,
/// weighted by the grains' crossfades — about half its energy early, half
/// late, which is the nature of the method and reported rather than
/// judged. What is judged: their centre of energy sits on the declared
/// delay, click after click wherever it falls in a grain — what keeps a
/// shifted drum on the beat — and every click comes out at much the same
/// level, none lost between grains.
pub(super) fn click_train(mode: Mode, semi: f32) -> Clicks {
    let index = Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32;
    let mut p = shifter(FS, &[(PARAM_MODE, index), (PARAM_SEMI, semi)]);
    let late = p.latency();
    let frames = FS as usize * 8;
    let mut x = vec![0.0f32; frames];
    let places: Vec<usize> = (FS as usize / 2..frames - late - CLICK_GAP).step_by(CLICK_GAP).collect();
    places.iter().for_each(|&at| x[at] = 0.8);
    let y = mono(&mut p, &x, 256);
    let half = CLICK_GAP / 2;
    let (mut centres, mut early, mut levels) = (Vec::new(), 0.0, Vec::new());
    for &at in &places {
        let energy: Vec<f64> = y[at + late - half..at + late + half].iter().map(|v| f64::from(*v).powi(2)).collect();
        let total: f64 = energy.iter().sum::<f64>().max(1e-30);
        centres.push(energy.iter().enumerate().map(|(i, e)| i as f64 * e).sum::<f64>() / total - half as f64);
        early += energy[..half - FS as usize / 1000].iter().sum::<f64>() / total;
        levels.push(10.0 * (total / 0.64).log10());
    }
    let ms = |frames: f64| frames * 1000.0 / FS;
    let count = places.len() as f64;
    Clicks {
        centre_ms: ms(centres.iter().sum::<f64>() / count),
        worst_ms: ms(centres.iter().fold(0.0f64, |a, &c| a.max(c.abs()))),
        early_db: 10.0 * (early / count).max(1e-30).log10(),
        level_db: levels.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &l| (lo.min(l), hi.max(l))),
    }
}

#[test]
fn tape_keeps_a_click_on_its_place() {
    for semi in [0.0f32, -12.0, -5.0, 5.0, 12.0] {
        let c = click_train(Mode::Tape, semi);
        println!(
            "tape {semi:+3} st: clicks centred {:+.2} ms (worst {:.2}), {:.1} dB early, level {:+.1} to {:+.1} dB",
            c.centre_ms, c.worst_ms, c.early_db, c.level_db.0, c.level_db.1
        );
        assert!(c.centre_ms.abs() <= 0.5, "tape {semi:+}: the clicks sit {:+.2} ms off their place", c.centre_ms);
        assert!(c.worst_ms <= 3.0, "tape {semi:+}: a click sits {:.2} ms off its place", c.worst_ms);
        assert!(c.level_db.1 - c.level_db.0 <= 4.0, "tape {semi:+}: clicks come out unevenly: {c:?}");
        if semi == 0.0 {
            assert!(c.early_db < -100.0 && c.worst_ms < 0.05, "at no shift a click is the click: {c:?}");
        }
    }
}
