//! What folds back: a 5 kHz tone driven through every curve, and all the
//! energy below 20 kHz that is not one of its harmonics, against the whole
//! signal (the house's own measure, `testkit::alias_db`) — for the
//! saturator as built, and for the same curve run plainly at the session's
//! rate, which is what the method is for.

use super::*;
use crate::testkit::alias_db;

/// The tone: not a whole fraction of the rate, so its folded harmonics land
/// between its own.
const TONE: f64 = 4_987.0;
const N: usize = 32_768;
/// The most that may fold back below 20 kHz, all of it together, against
/// the whole signal.
const ALIAS_TARGET_DB: f64 = -75.0;

/// The tone through the saturator, past its glides.
fn through(settings: &[(usize, f32)]) -> Vec<f32> {
    let mut s = saturator(settings);
    let out = render(&mut s, &sine(TONE, 0.5, N + 8_192), 512);
    out[8_192..].to_vec()
}

/// The same curve, driven the same, sample by sample at 48 kHz: what a
/// plain saturator does.
fn plain(mode: Mode, drive_db: f64) -> Vec<f32> {
    let g = db_to_gain(drive_db);
    sine(TONE, 0.5, N).iter().map(|&x| mode.curve(g * f64::from(x)) as f32).collect()
}

/// **The method earns its place.** A 5 kHz tone at −6 dBFS — a hard test:
/// its fifth harmonic is already past the band — driven through every
/// curve: up to 24 dB of drive all that folds below 20 kHz together stays
/// under the target (the folder, whose harmonics multiply with the drive,
/// under a target 5 dB looser); at 36 dB, where every curve squares the
/// tone off, it is still 30 dB under the same curve run plainly.
#[test]
fn what_folds_back_is_far_down() {
    for mode in Mode::ALL {
        for drive in [12.0f32, 24.0, 36.0] {
            let ours = alias_db(&through(&[(PARAM_MODE, mode_index(mode)), (PARAM_DRIVE, drive)]), &[TONE], FS, 20_000.0);
            let naive = alias_db(&plain(mode, f64::from(drive)), &[TONE], FS, 20_000.0);
            println!("{mode:?} at {drive} dB: folded {ours:.1} dB (plain at 1x: {naive:.1} dB)");
            let target = if mode == Mode::Fold { ALIAS_TARGET_DB + 5.0 } else { ALIAS_TARGET_DB };
            if drive <= 24.0 {
                assert!(ours < target, "{mode:?} at {drive} dB folds back at {ours:.1} dB");
            } else {
                assert!(ours < naive - 30.0, "{mode:?} at {drive} dB folds back at {ours:.1} dB, plainly {naive:.1}");
            }
        }
    }
}

/// On a lower note — 1 kHz, where most of a mix lives — even the top of
/// the drive leaves almost nothing folded.
#[test]
fn a_lower_note_folds_less_still() {
    for mode in Mode::ALL {
        let mut s = saturator(&[(PARAM_MODE, mode_index(mode)), (PARAM_DRIVE, 36.0)]);
        let out = render(&mut s, &sine(1_001.0, 0.5, N + 8_192), 512);
        let ours = alias_db(&out[8_192..], &[1_001.0], FS, 20_000.0);
        println!("{mode:?} at 36 dB on 1 kHz: folded {ours:.1} dB");
        // The folder at the top of its drive folds the wave some twenty
        // times a cycle: a spectrum no oversampling short of absurd holds.
        let most = if mode == Mode::Fold { -45.0 } else { -65.0 };
        assert!(ours < most, "{mode:?} folds back at {ours:.1} dB on 1 kHz");
    }
}

/// The crush's aliasing is its point, and it is in tune: a tone crushed at
/// 12 kHz folds to exactly where an ideal sampler puts it — 12 kHz less
/// the tone — and the host grid's beat adds nothing near as loud between.
#[test]
fn the_crush_folds_where_a_sampler_would() {
    let out = through(&[(PARAM_MODE, mode_index(Mode::Tape)), (PARAM_DRIVE, 0.0), (PARAM_RATE, 12_000.0)]);
    let tone = crate::testkit::tone_amplitude(&out, TONE, FS);
    let fold = db(crate::testkit::tone_amplitude(&out, 12_000.0 - TONE, FS) / tone);
    let stray = [1_500.0, 4_000.0, 9_500.0, 15_500.0].map(|hz| db(crate::testkit::tone_amplitude(&out, hz, FS) / tone));
    println!("crushed at 12 kHz: the sampler's fold {fold:.1} dBc; between {stray:.1?} dBc");
    assert!(fold > -12.0, "the sampler's own fold is missing: {fold:.1} dBc");
    assert!(stray.iter().all(|&s| s < -70.0), "the clock beats with the host: {stray:?}");
}
