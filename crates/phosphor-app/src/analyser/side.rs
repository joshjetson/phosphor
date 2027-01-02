//! One side of an effect — what goes in, or what comes out — as the
//! analyser reads it: the newest frames summed to mono, their spectrum with
//! its ballistics, and their peak level with a meter's fall.

use phosphor_core::record_tap::TakeReader;
use phosphor_dsp::spectrum::{Spectrum, SILENT_DB};

use super::{BANDS, FFT_LEN, FLOOR_DB, LEVEL_FLOOR_DB, RELEASE_DB_PER_S};

/// How fast the level falls once the signal drops, as the strips' meters do.
const LEVEL_RELEASE_DB_PER_S: f32 = phosphor_core::engine::VU_RELEASE_DB_PER_SEC;

pub(super) struct Side {
    reader: TakeReader,
    /// The newest [`FFT_LEN`] frames, mono, written round from `at`.
    recent: Box<[f32]>,
    at: usize,
    /// Frames read since the last spectrum.
    pub(super) fresh: usize,
    /// The loudest sample since the last spectrum.
    loudest: f32,
    /// Each band's level as shown, in dBFS.
    pub(super) shown: Box<[f32; BANDS]>,
    /// The level as shown, in dBFS.
    pub(super) level_db: f32,
    /// This reading's spectrum, before the ballistics.
    reading: Box<[f32; BANDS]>,
}

impl Side {
    pub(super) fn new(reader: TakeReader) -> Self {
        Self {
            reader,
            recent: vec![0.0; FFT_LEN].into_boxed_slice(),
            at: 0,
            fresh: 0,
            loudest: 0.0,
            shown: Box::new([SILENT_DB; BANDS]),
            level_db: SILENT_DB,
            reading: Box::new([SILENT_DB; BANDS]),
        }
    }

    /// Take what came, the newest `most` frames of it at most — a stall
    /// lets the oldest go rather than reading them all — through `chunk`.
    pub(super) fn take(&mut self, chunk: &mut [f32], most: usize) {
        // A ring that filled while the screen stalled says so with a mark;
        // nothing here needs one, and a full mark ring would stop the tap.
        while self.reader.pop_mark().is_some() {}
        self.reader.skip_to_latest(most);
        loop {
            let got = self.reader.read(chunk);
            if got == 0 {
                break;
            }
            for &[l, r] in chunk[..got * 2].as_chunks::<2>().0 {
                let mono = (l + r) * 0.5;
                self.loudest = self.loudest.max(l.abs()).max(r.abs());
                self.recent[self.at] = mono;
                self.at = (self.at + 1) % FFT_LEN;
            }
            self.fresh += got;
        }
    }

    /// A new reading, `dt` milliseconds after the last: the spectrum of
    /// what came, each band lifted by its `tilt`, risen to at once and
    /// fallen from at the release — in decibels, so a side that is the
    /// other turned up by a constant is shown turned up by exactly that.
    /// Nothing came is silence, fallen to.
    pub(super) fn read(&mut self, spectrum: &mut Spectrum, tilt: &[f32; BANDS], dt_ms: f32) {
        let fall = RELEASE_DB_PER_S * dt_ms / 1000.0;
        if self.fresh == 0 {
            self.reading.fill(SILENT_DB);
        } else {
            let (recent, at) = (&self.recent, self.at);
            spectrum.read_db((0..FFT_LEN).map(|i| recent[(at + i) % FFT_LEN]), &mut self.reading[..]);
        }
        for ((shown, &now), &lift) in self.shown.iter_mut().zip(self.reading.iter()).zip(tilt.iter()) {
            *shown = (now + lift).max(*shown - fall).max(SILENT_DB);
        }
        let peak = if self.loudest > 0.0 { 20.0 * self.loudest.log10() } else { SILENT_DB };
        self.level_db = peak.max(self.level_db - LEVEL_RELEASE_DB_PER_S * dt_ms / 1000.0).max(SILENT_DB);
        self.fresh = 0;
        self.loudest = 0.0;
    }

    /// Whether anything is still to be seen: a band above the floor of the
    /// picture, or the level above the floor of a meter.
    pub(super) fn showing(&self) -> bool {
        self.level_db > LEVEL_FLOOR_DB || self.shown.iter().any(|&db| db > FLOOR_DB)
    }
}
