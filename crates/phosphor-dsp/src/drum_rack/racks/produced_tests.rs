//! What the two produced kits' tests share: striking several sounds at once
//! through the real rack, and the measure that tells two sounds apart.

use super::super::tests::{decay_time, note_on, peak, strike, SR};
use super::super::*;
use super::kit_basement_tests::bands;

/// `notes` struck together on `kit` at full velocity on one sample, rendered
/// for `seconds` through the real rack.
pub(super) fn together(kit: usize, notes: &[u8], seconds: f64, knobs: &[(usize, f32)]) -> Vec<f32> {
    let mut rack = DrumRack::new();
    rack.init(SR, 256);
    rack.set_parameter(P_KIT, kit_knob(kit));
    for &(index, value) in knobs {
        rack.set_parameter(index, value);
    }
    let hits: Vec<MidiEvent> = notes.iter().map(|&n| note_on(n, 127, 0)).collect();
    let blocks = (seconds * SR / 256.0) as usize;
    let mut out = Vec::with_capacity(blocks * 256);
    let mut block = vec![0.0f32; 256];
    for b in 0..blocks {
        block.fill(0.0);
        rack.process(&[], &mut [&mut block], if b == 0 { &hits } else { &[] });
        out.extend_from_slice(&block);
    }
    out
}

/// Peak over the RMS of everything above −40 dB, in dB: how hard a sound
/// was squeezed, which is a different sound and not a different level.
pub(super) fn crest(x: &[f32]) -> f64 {
    let n = ((decay_time(x, -40.0) * SR) as usize).clamp(1, x.len());
    let rms = (x[..n].iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / n as f64).sqrt();
    20.0 * (f64::from(peak(x)) / rms.max(1e-12)).log10()
}

/// What tells two sounds apart: what to call it, its spectral shape, its
/// times to −20 and to −40 dB, and its crest.
pub(super) struct Print {
    what: String,
    bands: Vec<f64>,
    ring: [f64; 2],
    crest: f64,
}

/// A full-velocity hit of `note` on `kit`, rendered for `seconds`.
pub(super) fn print(kit: usize, note: u8, seconds: f64, what: String) -> Print {
    let x = strike(kit, note, 127, seconds, &[]);
    Print { what, bands: bands(&x), ring: [decay_time(&x, -20.0), decay_time(&x, -40.0)], crest: crest(&x) }
}

/// Why two sounds are one sound at two pitches or two levels, if they are:
/// closer than 2.5 dB in spectral shape, than 40% in how long they ring —
/// to −20 dB, or to −40, which is where a gated sound and one left to ring
/// part company — and than 3 dB in how hard they were squeezed.
pub(super) fn alike(a: &Print, b: &Print) -> Option<String> {
    let shape =
        (a.bands.iter().zip(&b.bands).map(|(x, y)| (x - y).powi(2)).sum::<f64>() / a.bands.len() as f64).sqrt();
    let ring = (0..2).map(|k| (a.ring[k] / b.ring[k]).max(b.ring[k] / a.ring[k])).fold(0.0, f64::max);
    let squeeze = (a.crest - b.crest).abs();
    (!(shape > 2.5 || ring > 1.4 || squeeze > 3.0)).then(|| {
        format!(
            "{} and {}: {shape:.1} dB apart, rings {:.3?}/{:.3?} s, crests {:.1}/{:.1} dB",
            a.what, b.what, a.ring, b.ring, a.crest, b.crest
        )
    })
}
