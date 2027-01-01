//! A stereo signal held back a whole number of samples, to the bit.
//!
//! Moved here out of the limiter, which holds its dry and its listening
//! references back with it, so the gate's lookahead is the same delay:
//! the limiter's calls are unchanged, sample for sample.

/// A delay of whole samples: what goes in comes out `len` samples later,
/// exactly — no filter, no rounding. Its room is set when it is built; its
/// length can be set anywhere inside that room.
#[derive(Debug, Clone)]
pub(crate) struct FrameDelay {
    buf: Box<[[f32; 2]]>,
    len: usize,
    at: usize,
    /// How many silent frames have gone in in a row: once it reaches the
    /// length, everything held is silence, known without reading it.
    zeros: crate::delay_line::SilentRun,
}

impl FrameDelay {
    /// A delay of `len` samples, with room for no more; zero passes
    /// straight through.
    pub(crate) fn new(len: usize) -> Self {
        Self::with_room(len, len)
    }

    /// A delay of `len` samples with room for up to `room`.
    pub(crate) fn with_room(len: usize, room: usize) -> Self {
        Self { buf: vec![[0.0; 2]; room.max(len)].into_boxed_slice(), len, at: 0, zeros: crate::delay_line::SilentRun::EMPTY }
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill([0.0; 2]);
        self.at = 0;
        self.zeros = crate::delay_line::SilentRun::EMPTY;
    }

    /// Whether everything it holds is silence: what comes out is silence
    /// for as long as silence goes in, and a delay of silence is the same
    /// wherever its head is, so one that rests need not move.
    pub(crate) fn is_silent(&self) -> bool {
        self.zeros.covers(self.len)
    }

    /// Hold back `len` samples from now — at most the room it was built
    /// with — starting from silence. Real-time: nothing is allocated.
    pub(crate) fn set_len(&mut self, len: usize) {
        self.len = len.min(self.buf.len());
        self.clear();
    }

    /// How many samples it holds back.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// One frame in, the frame `len` samples older out.
    #[inline]
    pub(crate) fn next(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if self.len == 0 {
            return frame;
        }
        let out = std::mem::replace(&mut self.buf[self.at], frame);
        self.at = if self.at + 1 == self.len { 0 } else { self.at + 1 };
        self.zeros.push(frame == [0.0; 2]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_comes_out_exactly_len_later() {
        let mut d = FrameDelay::new(3);
        let out: Vec<f32> = (1..=6).map(|i| d.next([i as f32, -(i as f32)])[0]).collect();
        assert_eq!(out, [0.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
        assert_eq!(FrameDelay::new(0).next([5.0, 6.0]), [5.0, 6.0]);
    }

    /// A length set inside the room is that length, from silence.
    #[test]
    fn a_length_set_is_the_length_heard() {
        let mut d = FrameDelay::with_room(0, 8);
        assert_eq!(d.next([1.0, 1.0]), [1.0, 1.0]);
        d.set_len(2);
        let out: Vec<f32> = (1..=4).map(|i| d.next([i as f32, 0.0])[0]).collect();
        assert_eq!(out, [0.0, 0.0, 1.0, 2.0]);
        d.set_len(100);
        assert_eq!(d.len(), 8);
    }
}
