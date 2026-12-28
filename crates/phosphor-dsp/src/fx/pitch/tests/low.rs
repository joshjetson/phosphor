//! Low notes: an 808's sub, a bass's low E, a five-string's low B. A
//! splice can only land a whole period on when its search spans a period,
//! so these are the notes a short search gets wrong — measured with 8 ms
//! either side, a 41.2 Hz tone a fourth up put nothing on the wanted pitch
//! and a 27.5 Hz one an octave up came out 104 dB under it.

use super::meter::power;
use super::*;

/// The power within three bins of `hz`, in the power spectrum `s`: the
/// window's whole main lobe, so a tone between two bins reads its level
/// rather than up to 1.4 dB under it.
fn near(s: &[f64], hz: f64) -> f64 {
    let k = (hz * super::meter::N as f64 / FS).round() as usize;
    s[k - 3..=k + 3].iter().sum()
}

/// An 808: a sine falling from half as high again onto `hz` over its
/// first 60 ms, then held, dying away slowly.
fn eight_oh_eight(hz: f64, frames: usize) -> Vec<f32> {
    let mut phase = 0.0f64;
    (0..frames)
        .map(|i| {
            let t = i as f64 / FS;
            let pitch = hz * (1.0 + 0.5 * (1.0 - t / 0.06).max(0.0));
            phase += TAU * pitch / FS;
            (0.4 * (-t / 4.0).exp() * phase.sin()) as f32
        })
        .collect()
}

/// Every low note at every shift in `mode` (by its place in the list):
/// what lands on the wanted pitch within a decibel of the note's own
/// level, and nothing left at the old pitch less than 40 dB down.
fn low_notes_land(mode: f32) {
    let frames = super::meter::N + 2 * FS as usize;
    for (name, hz) in [("30 Hz", 30.0), ("low E", 41.2), ("A1", 55.0), ("808", 41.2)] {
        let x = if name == "808" { eight_oh_eight(hz, frames) } else { sine(hz, 0.4, frames, FS) };
        let dry = power(&x);
        for semi in [12.0f32, 5.0, -5.0, -12.0] {
            let mut p = shifter(FS, &[(PARAM_MODE, mode), (PARAM_SEMI, semi)]);
            let y = power(&mono(&mut p, &x, 128));
            let want = hz * (f64::from(semi) / 12.0).exp2();
            let landed = 10.0 * (near(&y, want) / near(&dry, hz)).log10();
            let left = 10.0 * (near(&y, hz) / near(&dry, hz)).log10();
            println!("mode {mode} {name} {semi:+} st: {landed:+.2} dB at {want:.1} Hz, {left:+.1} dB left at {hz} Hz");
            assert!(landed.abs() < 1.0, "mode {mode}, {name} {semi:+} st: {landed:+.2} dB on the wanted pitch");
            assert!(left < -40.0, "mode {mode}, {name} {semi:+} st: the old pitch is only {left:+.1} dB down");
        }
    }
}

#[test]
fn tape_lands_low_notes() {
    low_notes_land(0.0);
}

#[test]
fn the_harmonizer_lands_low_notes() {
    low_notes_land(1.0);
}
