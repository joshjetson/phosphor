//! A recording's loudness at every zoom, for drawing it on the lanes.
//!
//! The lanes draw a clip's waveform every frame, at whatever zoom the
//! player has, over whatever part of the take the clip shows. Reading the
//! samples for that would be the whole take per frame — tens of millions of
//! them for a song-length recording. So each take is reduced once to a
//! pyramid: the loudest sample in every block of [`BLOCK`] frames, then in
//! every four of those, and so on up. Any span of the take is then the
//! loudest of a handful of entries from the level whose blocks are just
//! finer than the span — constant work per column, however long the take
//! and however far out the zoom.
//!
//! The pyramids are kept per take on the drawing thread, keyed by the
//! buffer itself and let go of when it is: a take deleted and its undo step
//! gone takes its pyramid with it.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use phosphor_plugin::sample::SamplePcm;

/// Frames under one entry of the finest level.
pub const BLOCK: u64 = 256;

/// How many entries of one level make one of the next.
const FAN: u64 = 4;

/// One take, reduced.
#[derive(Debug, Clone)]
pub struct Peaks {
    /// `levels[k][i]` is the loudest sample, either channel, in frames
    /// `i * BLOCK * FAN^k .. (i + 1) * BLOCK * FAN^k`.
    levels: Vec<Vec<f32>>,
    frames: u64,
    /// The loudest sample anywhere — what a drawing normalises by.
    pub peak: f32,
}

impl Peaks {
    /// Reduce `pcm`: one pass over its samples.
    #[must_use]
    pub fn of(pcm: &SamplePcm) -> Self {
        let channels = usize::from(pcm.channels.max(1));
        let frames = pcm.frames();
        let finest: Vec<f32> = pcm
            .data
            .chunks(BLOCK as usize * channels)
            .map(|block| block.iter().fold(0.0f32, |m, s| m.max(s.abs())))
            .collect();
        let peak = finest.iter().copied().fold(0.0f32, f32::max);
        let mut levels = vec![finest];
        while levels.last().is_some_and(|l| l.len() > 1) {
            let coarser = levels[levels.len() - 1]
                .chunks(FAN as usize)
                .map(|group| group.iter().copied().fold(0.0f32, f32::max))
                .collect();
            levels.push(coarser);
        }
        Self { levels, frames, peak }
    }

    /// The loudest sample in frames `from..to` — to the resolution of the
    /// level whose blocks are just finer than the span, so it may reach a
    /// block past either end. Nothing outside the take is loud.
    #[must_use]
    pub fn peak(&self, from: i64, to: i64) -> f32 {
        let from = from.max(0) as u64;
        let to = (to.max(0) as u64).min(self.frames);
        if to <= from {
            return 0.0;
        }
        let span = to - from;
        let mut level = 0usize;
        let mut size = BLOCK;
        while level + 1 < self.levels.len() && size * FAN * 2 <= span {
            level += 1;
            size *= FAN;
        }
        let entries = &self.levels[level];
        let first = (from / size) as usize;
        let last = (to.div_ceil(size) as usize).min(entries.len());
        entries[first.min(last)..last].iter().copied().fold(0.0f32, f32::max)
    }
}

thread_local! {
    /// Every take drawn on this thread, while it lives.
    static CACHE: RefCell<Vec<(Weak<SamplePcm>, Arc<Peaks>)>> = const { RefCell::new(Vec::new()) };
}

/// The pyramid for `pcm`, made the first time it is asked for. Takes that
/// no longer exist are let go of whenever a new one is made.
#[must_use]
pub fn of(pcm: &Arc<SamplePcm>) -> Arc<Peaks> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        // Alive as well as at the same address: a freed take's address can
        // be handed to the next recording.
        let same = |held: &Weak<SamplePcm>| held.strong_count() > 0 && held.as_ptr() == Arc::as_ptr(pcm);
        if let Some((_, peaks)) = cache.iter().find(|(held, _)| same(held)) {
            return Arc::clone(peaks);
        }
        cache.retain(|(held, _)| held.strong_count() > 0);
        let peaks = Arc::new(Peaks::of(pcm));
        cache.push((Arc::downgrade(pcm), Arc::clone(&peaks)));
        peaks
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(data: Vec<f32>, channels: u16) -> Arc<SamplePcm> {
        Arc::new(SamplePcm { data, channels, sample_rate: 48_000.0 })
    }

    #[test]
    fn a_span_reads_its_loudest_sample_at_any_length() {
        let mut data = vec![0.01f32; 1_000_000];
        data[500_000] = -0.8;
        data[10] = 0.3;
        let peaks = Peaks::of(&pcm(data, 1));
        assert!((peaks.peak - 0.8).abs() < 1e-6);
        assert!((peaks.peak(499_000, 501_000) - 0.8).abs() < 1e-6, "a short span missed the peak");
        assert!((peaks.peak(0, 1_000_000) - 0.8).abs() < 1e-6, "the whole take missed it");
        assert!((peaks.peak(0, 100) - 0.3).abs() < 1e-6);
        // Far from both, the level of the rest — to the nearest block.
        assert!((peaks.peak(200_000, 300_000) - 0.01).abs() < 1e-6);
        assert_eq!(peaks.peak(2_000_000, 3_000_000), 0.0, "past the end is not silence");
        assert_eq!(peaks.peak(-500, -1), 0.0);
    }

    #[test]
    fn both_channels_count() {
        let peaks = Peaks::of(&pcm(vec![0.1, -0.6, 0.2, 0.0], 2));
        assert!((peaks.peak(0, 2) - 0.6).abs() < 1e-6);
    }

    #[test]
    fn a_take_is_reduced_once_and_let_go_of_with_it() {
        let take = pcm(vec![0.5; 10_000], 1);
        let first = of(&take);
        assert!(Arc::ptr_eq(&first, &of(&take)), "the take was reduced twice");
        drop(take);
        let other = pcm(vec![0.25; 10], 1);
        let _ = of(&other);
        CACHE.with(|c| assert_eq!(c.borrow().len(), 1, "a dead take's pyramid was kept"));
    }
}
