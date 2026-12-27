//! The scope's reading of the mix: the last few thousand frames of what
//! leaves for the speakers, for the vectorscope; the spectrum of them as a
//! stack of ridges, newest first, for the waterfall; and the stereo
//! readouts, smoothed so they can be read.
//!
//! The audio thread's whole share is a copy of the master into a ring
//! (`MixerCommand::SetScopeTap`), and only while the scope is open. All the
//! rest is here, on the screen's thread, and bounded a frame: what came is
//! read up to [`MOST_FRAMES`] (a stall drops the oldest rather than reading
//! them all), and at most one spectrum is worked out a frame, one every
//! [`RIDGE_MS`].

use phosphor_core::record_tap::{record_tap, RecordTap, TakeReader, TapKeep};
use phosphor_dsp::spectrum::{self, Spectrum, Stereo, BANDS, FFT_LEN};

/// Frames kept for the picture: the spectrum's length.
pub const KEPT: usize = FFT_LEN;

/// Frames the vectorscope draws: the newest 20 ms or so.
pub const TRACE: usize = 1024;

/// Ridges kept: about a second of them.
pub const RIDGES: usize = 12;

/// How often a new ridge is read.
pub const RIDGE_MS: u64 = 80;

/// The most frames read a frame: a few frames' worth at any rate. More
/// waiting means the screen stalled, and the oldest are let go.
pub const MOST_FRAMES: usize = 8_192;

/// How quickly the readouts follow, per frame read: about 300 ms.
const SMOOTH_MS: f32 = 300.0;

/// How far a ridge sinks each time no sound came, when the song is
/// stopped or there is no sound device.
const SINK: f32 = 0.12;

/// The scope's reading.
pub struct Scope {
    reader: TakeReader,
    /// The newest [`KEPT`] frames, interleaved, written round from `at`.
    recent: Box<[f32]>,
    at: usize,
    /// Frames read since the last ridge.
    fresh: usize,
    chunk: Box<[f32]>,
    spectrum: Spectrum,
    ridges: Box<[[f32; BANDS]; RIDGES]>,
    newest: usize,
    last_ridge_ms: u64,
    last_ms: u64,
    /// The readouts, smoothed, or `None` while nothing is heard.
    pub stereo: Option<Stereo>,
}

impl std::fmt::Debug for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scope").field("stereo", &self.stereo).finish_non_exhaustive()
    }
}

impl Scope {
    /// A scope for audio at `sample_rate`, with the mixer's end of its
    /// ring and what the screen must keep of it while the mixer holds it.
    #[must_use]
    pub fn open(sample_rate: u32) -> (Self, RecordTap, TapKeep) {
        let (tap, reader, keep) = record_tap(sample_rate);
        (Self::reading(reader, sample_rate), tap, keep)
    }

    fn reading(reader: TakeReader, sample_rate: u32) -> Self {
        Self {
            reader,
            recent: vec![0.0; KEPT * 2].into_boxed_slice(),
            at: 0,
            fresh: 0,
            chunk: vec![0.0; 1024 * 2].into_boxed_slice(),
            spectrum: Spectrum::new(sample_rate),
            ridges: Box::new([[0.0; BANDS]; RIDGES]),
            newest: 0,
            last_ridge_ms: 0,
            last_ms: 0,
            stereo: None,
        }
    }

    /// Read what came since the last frame, and a new ridge when one is
    /// due. Bounded: [`MOST_FRAMES`] read, one spectrum.
    pub fn update(&mut self, now_ms: u64) {
        // Marks mean nothing to the scope; a full mark ring would only
        // count them lost.
        while self.reader.pop_mark().is_some() {}
        self.reader.skip_to_latest(MOST_FRAMES);
        loop {
            let got = self.reader.read(&mut self.chunk);
            if got == 0 {
                break;
            }
            for &[l, r] in self.chunk[..got * 2].as_chunks::<2>().0 {
                self.recent[self.at * 2] = l;
                self.recent[self.at * 2 + 1] = r;
                self.at = (self.at + 1) % KEPT;
            }
            self.fresh += got;
        }
        let dt = now_ms.saturating_sub(self.last_ms) as f32;
        self.last_ms = now_ms;
        if now_ms.saturating_sub(self.last_ridge_ms) < RIDGE_MS {
            return;
        }
        self.last_ridge_ms = now_ms;
        let next = (self.newest + 1) % RIDGES;
        if self.fresh == 0 {
            // Nothing came: the picture sinks to silence rather than
            // freezing on the last thing heard.
            let mut sunk = self.ridges[self.newest];
            sunk.iter_mut().for_each(|b| *b = (*b - SINK).max(0.0));
            self.ridges[next] = sunk;
            self.stereo = None;
        } else {
            let (recent, at) = (&self.recent, self.at);
            let mono = (0..KEPT).map(|i| {
                let f = (at + i) % KEPT;
                (recent[f * 2] + recent[f * 2 + 1]) * 0.5
            });
            let mut ridge = [0.0; BANDS];
            self.spectrum.read(mono, &mut ridge);
            self.ridges[next] = ridge;
            self.stereo = self.smoothed(spectrum::stereo(&self.recent), dt.max(RIDGE_MS as f32));
        }
        self.newest = next;
        self.fresh = 0;
    }

    /// The readouts moved toward `now` by `dt` milliseconds' worth.
    fn smoothed(&self, now: Option<Stereo>, dt: f32) -> Option<Stereo> {
        let now = now?;
        let Some(was) = self.stereo else { return Some(now) };
        let k = 1.0 - (-dt / SMOOTH_MS).exp();
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Some(Stereo {
            correlation: mix(was.correlation, now.correlation),
            width: mix(was.width, now.width),
            balance_db: mix(was.balance_db, now.balance_db),
        })
    }

    /// The newest [`TRACE`] frames, oldest first, as left/right pairs.
    pub fn trace(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        (KEPT - TRACE..KEPT).map(move |i| {
            let f = (self.at + i) % KEPT;
            (self.recent[f * 2], self.recent[f * 2 + 1])
        })
    }

    /// The ridges, newest first.
    pub fn ridges(&self) -> impl Iterator<Item = &[f32; BANDS]> + '_ {
        (0..RIDGES).map(move |k| &self.ridges[(self.newest + RIDGES - k) % RIDGES])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the tap carries reaches the picture: a tone pushed in lights
    /// its band on the next ridge, the readouts say it is mono, and a
    /// stall far longer than the scope keeps is let go of, not read.
    #[test]
    fn the_tap_reaches_the_picture_and_a_stall_is_dropped() {
        let (mut scope, mut tap, _keep) = Scope::open(48_000);
        let tone = |i: usize| 0.5 * (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin();
        for i in 0..48_000 {
            tap.push(tone(i), tone(i));
        }
        scope.update(RIDGE_MS);
        let band = (spectrum::position_of(1_000.0) * BANDS as f32) as usize;
        assert!(scope.ridges().next().unwrap()[band] > 0.8);
        let s = scope.stereo.unwrap();
        assert!(s.correlation > 0.99 && s.width < 0.01);
        assert_eq!(scope.reader.available(), 0, "the stall was not let go of");
        // Nothing more: the next ridge sinks.
        scope.update(2 * RIDGE_MS);
        assert!(scope.ridges().next().unwrap()[band] < 0.8);
        assert!(scope.stereo.is_none());
    }
}
