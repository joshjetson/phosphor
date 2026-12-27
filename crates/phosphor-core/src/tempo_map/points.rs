//! The points a map is built from — a tempo from a tick on, a signature
//! from a tick on — and a tempo as a number: stored, typed and shown.

use super::{Signature, MAX_CENTIBPM, MIN_CENTIBPM};

/// A tempo from `tick` on, in hundredths of a BPM. With `ramp`, the tempo
/// walks from this value to the next point's, evenly per beat; without, it
/// holds until the next point and jumps there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TempoPoint {
    pub tick: i64,
    pub centibpm: u32,
    pub ramp: bool,
}

impl TempoPoint {
    #[must_use]
    pub fn bpm(&self) -> f64 {
        f64::from(self.centibpm) / 100.0
    }
}

/// A signature from `tick` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeterPoint {
    pub tick: i64,
    pub sig: Signature,
}

/// A tempo in BPM as the transport and the map store it: hundredths,
/// rounded to the nearest. The one conversion — the transport, the session
/// and the typed value all go through it — so a tempo written as `70.1`
/// reads back as 7010 hundredths, not the 7009 a truncation of
/// `70.1 × 100 = 7009.999…` gives, and a song saved and opened again keeps
/// its tempo. Anything not a number, or below zero, is zero.
#[must_use]
pub fn centibpm(bpm: f64) -> u32 {
    (bpm * 100.0).round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// Read a typed tempo: "128" or "128.5". The error is the sentence to show
/// the player. Two decimals are kept, which is what the map stores.
pub fn parse_bpm(text: &str) -> Result<u32, &'static str> {
    const SAY: &str = "tempo must be 20 to 999 bpm, e.g. 128 or 128.5";
    let bpm = text.trim().parse::<f64>().map_err(|_| SAY)?;
    if !bpm.is_finite() {
        return Err(SAY);
    }
    let centi = centibpm(bpm);
    if !(MIN_CENTIBPM..=MAX_CENTIBPM).contains(&centi) {
        return Err(SAY);
    }
    Ok(centi)
}

/// A tempo for the screen: "128", or "128.5" when it is not whole.
#[must_use]
pub fn bpm_words(centibpm: u32) -> String {
    let whole = centibpm / 100;
    match centibpm % 100 {
        0 => format!("{whole}"),
        f if f % 10 == 0 => format!("{whole}.{}", f / 10),
        f => format!("{whole}.{f:02}"),
    }
}
