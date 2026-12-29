//! A level a band, as a meter can draw it: what a filter-bank effect — the
//! vocoder — publishes for its face, and what an analyser could later.
//!
//! The same design as [`super::GrMeter`]: the audio thread sees every
//! sample, so it hands over each band's loudest in the block, applies
//! the visual release and publishes values that are ready to draw; the UI
//! reads a few atomics and paints them. Sized once, for the most bands
//! there are, so nothing is ever allocated while audio runs.

use std::sync::atomic::{AtomicU32, Ordering};

/// The most bands a meter carries.
pub const BAND_LANES: usize = 40;

/// How long a band's bar takes to fall, as a one-pole time constant: the
/// usual 300 ms visual release.
pub const BAND_RELEASE_SECONDS: f32 = 0.3;

/// What a band at rest reads, in decibels.
pub const BAND_FLOOR_DB: f32 = -120.0;

/// The switches a face shows beside the bands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BandFlags {
    /// The effect has everything it needs to sound (a vocoder its voice and
    /// its carrier).
    pub engaged: bool,
    /// A hold is in, and whether it holds nothing.
    pub holding: bool,
    pub held_nothing: bool,
}

impl BandFlags {
    fn to_bits(self) -> u32 {
        u32::from(self.engaged) | u32::from(self.holding) << 1 | u32::from(self.held_nothing) << 2
    }
    fn from_bits(bits: u32) -> Self {
        Self { engaged: bits & 1 != 0, holding: bits & 2 != 0, held_nothing: bits & 4 != 0 }
    }
}

/// One block's readings, as the effect hands them over: linear levels.
#[derive(Debug, Clone, Copy)]
pub struct BandBlock<'a> {
    /// Each band's loudest in the block.
    pub level: &'a [f32],
    /// Each band's carrier level, as its follower stands at the block's
    /// end: a follower that rises at once is already a peak.
    pub carrier: &'a [f32],
    /// How unvoiced the input was at its most, 0 to 1.
    pub unvoiced: f32,
    pub flags: BandFlags,
    /// A pitch the effect is singing, hertz, when it sings one.
    pub pitch: Option<f32>,
}

/// What the UI reads: each band's level and its carrier's, in decibels
/// after the visual release, and the face's switches.
#[derive(Debug)]
pub struct BandMeter {
    bands: AtomicU32,
    level: [AtomicU32; BAND_LANES],
    carrier: [AtomicU32; BAND_LANES],
    unvoiced: AtomicU32,
    flags: AtomicU32,
    pitch: AtomicU32,
}

impl Default for BandMeter {
    fn default() -> Self {
        Self::new()
    }
}

fn floor() -> AtomicU32 {
    AtomicU32::new(BAND_FLOOR_DB.to_bits())
}

fn db(level: f32) -> f32 {
    if level > 0.0 { (20.0 * level.log10()).max(BAND_FLOOR_DB) } else { BAND_FLOOR_DB }
}

impl BandMeter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            bands: AtomicU32::new(0),
            level: std::array::from_fn(|_| floor()),
            carrier: std::array::from_fn(|_| floor()),
            unvoiced: AtomicU32::new(0.0f32.to_bits()),
            flags: AtomicU32::new(0),
            pitch: AtomicU32::new(f32::NAN.to_bits()),
        }
    }

    /// Every band back to rest.
    pub fn reset(&self) {
        self.bands.store(0, Ordering::Relaxed);
        for cell in self.level.iter().chain(&self.carrier) {
            cell.store(BAND_FLOOR_DB.to_bits(), Ordering::Relaxed);
        }
        self.unvoiced.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.flags.store(0, Ordering::Relaxed);
        self.pitch.store(f32::NAN.to_bits(), Ordering::Relaxed);
    }

    /// One block's readings, `frames` long at `sample_rate`: each bar rises
    /// to its block's loudest at once and falls at the visual release. Run
    /// on the audio thread, the only writer; constant work a band.
    pub fn publish(&self, block: &BandBlock<'_>, frames: usize, sample_rate: f32) {
        let bands = block.level.len().min(BAND_LANES);
        self.bands.store(bands as u32, Ordering::Relaxed);
        // A one-pole in decibels falls by a fixed number of them a second:
        // the release, as a step for this block.
        let fall = 8.685_89 * frames as f32 / (BAND_RELEASE_SECONDS * sample_rate.max(1.0));
        for (cells, values) in [(&self.level, block.level), (&self.carrier, block.carrier)] {
            for (cell, &value) in cells.iter().zip(values).take(bands) {
                let shown = f32::from_bits(cell.load(Ordering::Relaxed));
                cell.store(db(value).max(shown - fall).max(BAND_FLOOR_DB).to_bits(), Ordering::Relaxed);
            }
        }
        let unvoiced = f32::from_bits(self.unvoiced.load(Ordering::Relaxed));
        let decay = (-(frames as f32) / (BAND_RELEASE_SECONDS * sample_rate.max(1.0))).exp();
        self.unvoiced.store(block.unvoiced.max(unvoiced * decay).to_bits(), Ordering::Relaxed);
        self.flags.store(block.flags.to_bits(), Ordering::Relaxed);
        self.pitch.store(block.pitch.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);
    }

    /// How many bands the effect is running.
    #[must_use]
    pub fn bands(&self) -> usize {
        self.bands.load(Ordering::Relaxed) as usize
    }

    /// Band `band`'s level and its carrier's, in decibels.
    #[must_use]
    pub fn band(&self, band: usize) -> (f32, f32) {
        match (self.level.get(band), self.carrier.get(band)) {
            (Some(l), Some(c)) => (f32::from_bits(l.load(Ordering::Relaxed)), f32::from_bits(c.load(Ordering::Relaxed))),
            _ => (BAND_FLOOR_DB, BAND_FLOOR_DB),
        }
    }

    /// How unvoiced the input is, 0 to 1, after the visual release.
    #[must_use]
    pub fn unvoiced(&self) -> f32 {
        f32::from_bits(self.unvoiced.load(Ordering::Relaxed))
    }

    #[must_use]
    pub fn flags(&self) -> BandFlags {
        BandFlags::from_bits(self.flags.load(Ordering::Relaxed))
    }

    /// The pitch the effect sings, hertz, when it sings one.
    #[must_use]
    pub fn pitch(&self) -> Option<f32> {
        Some(f32::from_bits(self.pitch.load(Ordering::Relaxed))).filter(|p| p.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar rises at once and falls at the release, the same at any block
    /// size; the switches come through.
    #[test]
    fn a_bar_rises_at_once_and_falls_at_the_release() {
        let meter = BandMeter::new();
        let flags = BandFlags { engaged: true, holding: true, held_nothing: false };
        let loud = [0.5f32, 0.0];
        meter.publish(&BandBlock { level: &loud, carrier: &loud, unvoiced: 1.0, flags, pitch: Some(220.0) }, 64, 48_000.0);
        let (level, _) = meter.band(0);
        assert!((level - 20.0 * 0.5f32.log10()).abs() < 1e-4);
        assert_eq!(meter.band(1).0, BAND_FLOOR_DB);
        assert_eq!(meter.flags(), flags);
        assert_eq!(meter.pitch(), Some(220.0));
        // Silence for 300 ms: 8.7 dB down, in blocks of any size.
        let quiet = [0.0f32, 0.0];
        for _ in 0..(14_400 / 64) {
            meter.publish(&BandBlock { level: &quiet, carrier: &quiet, unvoiced: 0.0, flags, pitch: None }, 64, 48_000.0);
        }
        let fallen = level - meter.band(0).0;
        assert!((fallen - 8.686).abs() < 0.01, "the bar fell {fallen} dB in 300 ms");
        assert_eq!(meter.bands(), 2);
    }
}
