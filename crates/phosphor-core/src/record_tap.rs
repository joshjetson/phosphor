//! An audio track's recording, on its way from the audio thread to disk.
//!
//! The audio thread does the least it can: while an armed audio track is
//! recording it pushes the raw input — before monitoring, before the
//! fader — into a ring of its own, and drops small marks into a second
//! ring saying where in that stream a take starts, where the loop wrapped,
//! where recording stopped and where a pass was thrown away. Everything
//! else — files, names, the copy the screen plays back — happens on a
//! writer thread in the application, which reads both rings.
//!
//! Marks are placed by frame: the count of frames the track has recorded
//! since it was made. That count is the only clock the writer needs. It is
//! the samples in the ring, plus the frames a full ring had no room for:
//! those are counted all the same and reported by a [`TakeMark::Gap`], so
//! a disk that falls behind loses a stretch of the take — filled with
//! silence and said so — rather than pulling the rest of it early.
//!
//! The rings are shared, and a third holder — [`TapKeep`] — goes to the
//! screen, which lets go only once both ends are gone: a track removed
//! while the writer had already forgotten it would otherwise make the
//! audio thread's drop of its end the one that frees four seconds of ring.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;

/// Frames of input the ring holds before a slow disk starts losing them:
/// seconds of stereo. The writer drains it every few milliseconds.
const RING_SECONDS: usize = 4;

/// Marks the ring holds — far more than a writer that is keeping up will
/// ever leave in it.
const MARK_CAPACITY: usize = 256;

/// A boundary in the recording, by frame of the track's stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeMark {
    /// A take starts at `frame`, which is song tick `tick`, with
    /// `channels` of input — the computer's own sound when `computer`,
    /// which arrives late by its own measure rather than the interface's.
    Start { frame: u64, tick: i64, channels: u16, computer: bool },
    /// The loop wrapped at `frame`: the take so far ends there, and the
    /// next pass starts at song tick `tick`, the loop's start, with
    /// `channels` of input, from the computer when `computer`.
    Wrap { frame: u64, tick: i64, channels: u16, computer: bool },
    /// Recording stopped at `frame`.
    Stop { frame: u64 },
    /// The pass in progress is thrown away at `frame`. Looping, the next
    /// take starts at the next wrap; not looping, `restart` is the tick a
    /// new take starts at, straight away.
    Discard { frame: u64, restart: Option<i64> },
    /// The ring was full from `frame` on for `frames` frames — a disk that
    /// could not keep up. They are not in the ring; the writer writes
    /// silence in their place, so what follows stays where it was played.
    Gap { frame: u64, frames: u64 },
}

impl TakeMark {
    /// Where in the stream it falls.
    #[must_use]
    pub const fn frame(&self) -> u64 {
        match *self {
            Self::Start { frame, .. }
            | Self::Wrap { frame, .. }
            | Self::Stop { frame }
            | Self::Discard { frame, .. }
            | Self::Gap { frame, .. } => frame,
        }
    }
}

/// The audio thread's end.
pub struct RecordTap {
    samples: ringbuf::HeapProd<f32>,
    marks: ringbuf::HeapProd<TakeMark>,
    /// Frames recorded so far, the ones the ring had no room for included.
    frame: u64,
    /// Frames counted since `gap_from` that the ring had no room for, not
    /// yet reported by a [`TakeMark::Gap`].
    gap: u64,
    gap_from: u64,
    /// Marks the mark ring had no room for.
    lost_marks: Arc<AtomicU32>,
}

/// The writer's end.
pub struct TakeReader {
    samples: ringbuf::HeapCons<f32>,
    marks: ringbuf::HeapCons<TakeMark>,
    /// See [`RecordTap`]'s field of the same name.
    pub lost_marks: Arc<AtomicU32>,
}

/// What the screen holds of a tap so that neither end's drop is ever the
/// free: every allocation the two ends share.
pub struct TapKeep {
    samples: Arc<HeapRb<f32>>,
    marks: Arc<HeapRb<TakeMark>>,
    lost_marks: Arc<AtomicU32>,
}

impl TapKeep {
    /// The shared allocations, for a keeper that holds anything.
    #[must_use]
    pub fn into_parts(self) -> [Arc<dyn std::any::Any + Send + Sync>; 3] {
        [self.samples, self.marks, self.lost_marks]
    }
}

/// A linked pair for a track whose input runs at `sample_rate`, and what
/// the screen keeps of it.
#[must_use]
pub fn record_tap(sample_rate: u32) -> (RecordTap, TakeReader, TapKeep) {
    tap_of(sample_rate.max(1) as usize * RING_SECONDS, MARK_CAPACITY)
}

/// A pair whose ring holds `frames` frames, for a reader that wants only
/// what is playing now and lets a stall's excess go — an analyser — and
/// what the screen keeps of it.
#[must_use]
pub fn short_tap(frames: usize) -> (RecordTap, TakeReader, TapKeep) {
    tap_of(frames.max(1), MARK_CAPACITY)
}

/// A pair whose rings hold `frames` frames and `marks` marks.
fn tap_of(frames: usize, marks: usize) -> (RecordTap, TakeReader, TapKeep) {
    let samples_rb = Arc::new(HeapRb::<f32>::new(frames * 2));
    let marks_rb = Arc::new(HeapRb::<TakeMark>::new(marks));
    let lost_marks = Arc::new(AtomicU32::new(0));
    let keep = TapKeep {
        samples: Arc::clone(&samples_rb),
        marks: Arc::clone(&marks_rb),
        lost_marks: Arc::clone(&lost_marks),
    };
    let (samples, samples_out) = samples_rb.split();
    let (marks, marks_out) = marks_rb.split();
    (
        RecordTap { samples, marks, frame: 0, gap: 0, gap_from: 0, lost_marks: Arc::clone(&lost_marks) },
        TakeReader { samples: samples_out, marks: marks_out, lost_marks },
        keep,
    )
}

impl RecordTap {
    /// The frame the next one pushed will be.
    #[must_use]
    pub const fn frame(&self) -> u64 {
        self.frame
    }

    /// One frame, as a left/right pair — a mono take's two are the same.
    /// A full ring counts it into a gap rather than waiting; the gap is
    /// reported the moment there is room again, ahead of the frame that
    /// found it.
    #[inline]
    pub fn push(&mut self, l: f32, r: f32) {
        if self.samples.vacant_len() < 2 || !self.close_gap() {
            if self.gap == 0 {
                self.gap_from = self.frame;
            }
            self.gap += 1;
        } else {
            self.samples.push_slice(&[l, r]);
        }
        self.frame += 1;
    }

    /// A block of interleaved stereo frames, each as [`Self::push`] takes
    /// one — the master's whole block, for a set or the scope.
    #[inline]
    pub fn push_block(&mut self, frames: &[f32]) {
        for &[l, r] in frames.as_chunks::<2>().0 {
            self.push(l, r);
        }
    }

    /// A boundary, at the frame the next push will be — behind any gap
    /// still unreported, so the writer meets them in stream order. A full
    /// mark ring cannot happen while the writer runs; if it does, the mark
    /// is lost and counted, and the screen says so.
    pub fn mark(&mut self, mark: TakeMark) {
        if !self.close_gap() || self.marks.try_push(mark).is_err() {
            self.lost_marks.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Report the gap in progress, if there is one. Answers whether none is
    /// left unreported.
    fn close_gap(&mut self) -> bool {
        if self.gap == 0 {
            return true;
        }
        let reported = self.marks.try_push(TakeMark::Gap { frame: self.gap_from, frames: self.gap }).is_ok();
        if reported {
            self.gap = 0;
        }
        reported
    }
}

impl TakeReader {
    /// The next mark, without taking it.
    #[must_use]
    pub fn peek_mark(&self) -> Option<TakeMark> {
        self.marks.first().copied()
    }

    /// Take the next mark.
    pub fn pop_mark(&mut self) -> Option<TakeMark> {
        self.marks.try_pop()
    }

    /// Frames waiting to be read.
    #[must_use]
    pub fn available(&self) -> usize {
        self.samples.occupied_len() / 2
    }

    /// Let go of all but the newest `keep` frames waiting — for a reader
    /// that wants what is playing now, the scope, after a stall.
    pub fn skip_to_latest(&mut self, keep: usize) {
        let extra = self.available().saturating_sub(keep);
        self.samples.skip(extra * 2);
    }

    /// Read up to `out.len() / 2` frames into `out`, as pairs. Answers how
    /// many frames came.
    pub fn read(&mut self, out: &mut [f32]) -> usize {
        let whole = out.len() - out.len() % 2;
        self.samples.pop_slice(&mut out[..whole]) / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_marks_arrive_in_order() {
        let (mut tap, mut reader, _keep) = tap_of(8, 8);
        tap.mark(TakeMark::Start { frame: tap.frame(), tick: 0, channels: 1, computer: false });
        for i in 0..4 {
            tap.push(i as f32, i as f32);
        }
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        assert_eq!(reader.pop_mark(), Some(TakeMark::Start { frame: 0, tick: 0, channels: 1, computer: false }));
        let mut out = [0.0; 8];
        assert_eq!(reader.read(&mut out), 4);
        assert_eq!(out, [0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0]);
        assert_eq!(reader.pop_mark(), Some(TakeMark::Stop { frame: 4 }));
    }

    /// A full ring keeps time: the frames it had no room for are counted,
    /// reported as one gap where they fell, and everything after keeps its
    /// own frame.
    #[test]
    fn a_full_ring_reports_a_gap_and_keeps_time() {
        let (mut tap, mut reader, _keep) = tap_of(4, 8);
        for i in 0..6 {
            tap.push(i as f32, i as f32);
        }
        assert_eq!(tap.frame(), 6, "the frames with no room stopped the clock");
        let mut out = [0.0; 8];
        assert_eq!(reader.read(&mut out), 4);
        // Room again: the gap is reported ahead of the frame that found it.
        tap.push(6.0, 6.0);
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        assert_eq!(reader.pop_mark(), Some(TakeMark::Gap { frame: 4, frames: 2 }));
        assert_eq!(reader.pop_mark(), Some(TakeMark::Stop { frame: 7 }));
        assert_eq!(reader.read(&mut out), 1);
        assert_eq!(out[..2], [6.0, 6.0]);
        assert_eq!(reader.lost_marks.load(Ordering::Relaxed), 0);
    }

    /// A mark with no room is counted, and a gap still to report goes
    /// ahead of the next mark rather than after it.
    #[test]
    fn a_full_mark_ring_counts_what_it_loses() {
        let (mut tap, reader, _keep) = tap_of(1, 2);
        tap.push(0.0, 0.0);
        tap.push(1.0, 1.0);
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        assert_eq!(reader.peek_mark(), Some(TakeMark::Gap { frame: 1, frames: 1 }));
        tap.mark(TakeMark::Stop { frame: tap.frame() });
        assert_eq!(reader.lost_marks.load(Ordering::Relaxed), 1);
    }
}
