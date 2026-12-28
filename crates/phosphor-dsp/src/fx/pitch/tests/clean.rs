//! Clean mode measured by the same instruments as tape: the spectral
//! stretch, then the exact resampler.

use super::*;

const CLEAN: f32 = 2.0;

#[test]
fn clean_lands_on_the_note_at_a_low_e() {
    super::accuracy::worst_error(Mode::Clean, 82.41);
}

#[test]
fn clean_lands_on_the_note_at_110() {
    super::accuracy::worst_error(Mode::Clean, 110.0);
}

#[test]
fn clean_lands_on_the_note_at_440() {
    super::accuracy::worst_error(Mode::Clean, 440.0);
}

#[test]
fn clean_lands_on_the_note_at_3k() {
    super::accuracy::worst_error(Mode::Clean, 3_000.0);
}

#[test]
fn clean_lands_every_harmonic_of_a_saw() {
    super::accuracy::saw_harmonics(Mode::Clean);
}

#[test]
fn clean_does_not_drift() {
    super::accuracy::no_drift(Mode::Clean);
}

/// **Clean is the mode for chords**: what lands away from the wanted notes
/// stays 38 dB under them on a chord, and on a bass under a chord within
/// 8 dB of the ideal through the same meter. A lone sine is tape's to keep
/// perfect: through the stretch it keeps a faint skirt, 45 dB under.
#[test]
fn clean_keeps_chords_clean() {
    for (name, semi, measured, ideal) in super::artefacts::warble(Mode::Clean, &[]) {
        let limit = match name {
            "chord C-E-G" => -38.0,
            "bass + chord" => ideal + 8.0,
            _ => (ideal + 3.0).max(-45.0),
        };
        assert!(measured <= limit, "clean {name} {semi:+}: {measured:.1} dB off-band against {limit:.1}");
    }
}

/// Clicks through clean: reported, as the plan asks, and held to staying
/// on their place on average and none lost.
#[test]
fn clean_keeps_a_click_on_its_place() {
    for semi in [0.0f32, -12.0, -5.0, 5.0, 12.0] {
        let c = super::artefacts::click_train(Mode::Clean, semi);
        println!(
            "clean {semi:+3} st: clicks centred {:+.2} ms (worst {:.2}), {:.1} dB early, level {:+.1} to {:+.1} dB",
            c.centre_ms, c.worst_ms, c.early_db, c.level_db.0, c.level_db.1
        );
        assert!(c.centre_ms.abs() <= 1.0, "clean {semi:+}: the clicks sit {:+.2} ms off their place", c.centre_ms);
        assert!(c.level_db.0 > -12.0, "clean {semi:+}: a click was nearly lost: {c:?}");
    }
}

#[test]
fn clean_takes_a_square_on_the_pitch() {
    super::clicks::a_square_on_the_pitch_does_not_click(CLEAN);
}

#[test]
fn clean_bypass_lands_on_the_delayed_dry() {
    super::clicks::the_bypass_lands_on_the_delayed_dry(CLEAN);
}

#[test]
fn a_cut_and_a_return_through_clean_do_not_click() {
    super::clicks::a_cut_and_a_return_do_not_click(CLEAN);
}

#[test]
fn clean_keeps_mono_mono() {
    super::stereo::mono_stays_mono(CLEAN, 3.0e-4);
}

#[test]
fn clean_keeps_the_sides_in_time() {
    super::stereo::the_sides_keep_their_time(CLEAN);
}

#[test]
fn clean_renders_the_same_in_any_blocks() {
    super::render::blocks_agree(CLEAN, &[]);
}
