//! Levels a player hears: the vocoder as loud as the patch it shapes, and
//! the fricatives on a dull carrier.

use super::speech::sentence;
use super::*;
use crate::filter::{Svf, SvfCoeffs};
use crate::meter::LoudnessMeter;

/// Integrated loudness, LUFS, of a stereo pair.
fn lufs(left: &[f32], right: &[f32]) -> f64 {
    let mut meter = LoudnessMeter::new(FS as u32);
    let interleaved: Vec<f32> = left.iter().zip(right).flat_map(|(&l, &r)| [l, r]).collect();
    meter.feed(&interleaved);
    meter.integrated().unwrap_or(-120.0)
}

/// `x` scaled to `db` dBFS RMS.
fn at_rms(mut x: Vec<f32>, db: f64) -> Vec<f32> {
    let scale = (10f64.powf(db / 20.0) / crate::testkit::rms(&x)) as f32;
    x.iter_mut().for_each(|s| *s *= scale);
    x
}

/// **As loud as the patch.** The default sound with a −18 dBFS RMS voice on
/// a −12 dBFS RMS saw chord comes out within 3 LU of the chord itself —
/// the output reference is calibrated by this.
#[test]
fn the_default_sound_is_as_loud_as_the_patch() {
    let voice = at_rms(sentence(), -18.0);
    let chord = at_rms(saw_chord(&[48.0, 52.0, 55.0], 0.1, voice.len()), -12.0);
    let dry = lufs(&chord, &chord);
    let (l, r) = run(&mut vocoder(&[]), &voice, &chord, 256);
    let vocoded = lufs(&l, &r);
    eprintln!("patch {dry:.1} LUFS, vocoded {vocoded:.1} LUFS ({:+.1} LU)", vocoded - dry);
    assert!((vocoded - dry).abs() <= 3.0, "the default sound is {:+.1} LU from the patch", vocoded - dry);
}

/// The 2–6 kHz energy of `x` over the samples `during` marks.
fn fricative_energy(x: &[f32], during: &[bool]) -> f64 {
    let (mut low, mut high) = (Svf::new(), Svf::new());
    let (lc, hc) = (SvfCoeffs::new(6_000.0, 0.707, FS), SvfCoeffs::new(2_000.0, 0.707, FS));
    x.iter()
        .zip(during)
        .map(|(&s, &on)| {
            let band = high.tick_with(low.tick_with(f64::from(s), lc).0, hc).2;
            if on { band * band } else { 0.0 }
        })
        .sum()
}

/// **`hiss` lets a fricative speak on a dull carrier.** On a pad with
/// nothing above 2 kHz, the 2–6 kHz energy of the output during the
/// sentence's fricatives, against the speech's own, rises with the hiss —
/// the level-aware measure the plan asked for, since the proxy reads every
/// band's shape and not its level. The sibilance pass is off, so what is
/// measured is the hiss alone.
#[test]
fn hiss_lets_a_fricative_speak() {
    let speech = sentence();
    // A dull pad: a saw chord low-passed hard at 1.5 kHz.
    let mut lp = [Svf::new(); 2];
    let c = SvfCoeffs::new(1_500.0, 0.707, FS);
    let pad: Vec<f32> = saw_chord(&[48.0, 52.0, 55.0], 0.1, speech.len())
        .iter()
        .map(|&s| lp.iter_mut().fold(f64::from(s), |x, f| f.tick_with(x, c).0) as f32)
        .collect();
    // The fricatives: where the speech's energy is mostly above 4 kHz.
    let mut detector = super::super::unvoiced::Unvoiced::new(FS);
    let during: Vec<bool> = speech.iter().map(|&s| detector.tick(f64::from(s)) > 0.5).collect();
    let own = fricative_energy(&speech, &during);
    let heard = |hiss: f32| {
        let out = mono(run(&mut vocoder(&[(PARAM_HISS, hiss), (PARAM_SIBILANCE, 0.0)]), &speech, &pad, 256));
        10.0 * (fricative_energy(&out, &during) / own).log10()
    };
    let (off, on) = (heard(0.0), heard(30.0));
    eprintln!("fricatives 2-6 kHz against the speech's: hiss off {off:.1} dB, 30% {on:.1} dB");
    assert!(on > off + 6.0, "the hiss did not lift the fricatives: {off:.1} to {on:.1} dB");
}
