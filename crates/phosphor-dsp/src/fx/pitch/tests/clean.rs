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

/// **Nothing is left at the old pitch, and a sub moves with the rest.** A
/// 55 Hz saw shifted up a fourth, an octave, or down a fourth leaves its
/// own fundamental more than 40 dB down (a sine an octave down too, where
/// the saw's second harmonic would land on it); and a sub-octave sine at
/// 27.5 Hz, as the house synth's bass patch has, comes out at its shifted
/// pitch within 1.5 dB of its level. A beat's bass shifted an octave up
/// once seemed to keep its fundamental only 6 dB down — it was the sub,
/// moved up onto it, exactly as it should be.
#[test]
fn clean_leaves_nothing_at_the_old_pitch_and_moves_a_sub() {
    use super::meter::power;
    let frames = super::meter::N + FS as usize;
    let near = |s: &[f64], hz: f64| {
        let k = (hz * super::meter::N as f64 / FS).round() as usize;
        s[k - 3..=k + 3].iter().copied().fold(0.0, f64::max)
    };
    let through = |x: &[f32], semi: f32| power(&mono(&mut shifter(FS, &[(PARAM_MODE, CLEAN), (PARAM_SEMI, semi)]), x, 128));
    let saw: Vec<f32> =
        (0..frames).map(|i| ((1..=30).map(|h| (TAU * 55.0 * f64::from(h) * i as f64 / FS).sin() / f64::from(h)).sum::<f64>() * 0.25) as f32).collect();
    let dry = power(&saw);
    for (semi, x) in [(12.0f32, &saw), (5.0, &saw), (-5.0, &saw), (-12.0, &sine(55.0, 0.25, frames, FS))] {
        let left = 10.0 * (near(&through(x, semi), 55.0) / near(&dry, 55.0)).log10();
        println!("{semi:+} st: 55 Hz left at {left:+.1} dB");
        assert!(left < -40.0, "{semi:+} st: the old fundamental is only {left:+.1} dB down");
    }
    let sub = sine(27.5, 0.25, frames, FS);
    let dry = power(&sub);
    for semi in [12.0f32, 5.0, -5.0, -12.0] {
        let moved = 27.5 * (f64::from(semi) / 12.0).exp2();
        let level = 10.0 * (near(&through(&sub, semi), moved) / near(&dry, 27.5)).log10();
        println!("{semi:+} st: the sub at {moved:.1} Hz, {level:+.1} dB");
        assert!(level.abs() < 1.5, "{semi:+} st: the sub came out {level:+.1} dB");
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
