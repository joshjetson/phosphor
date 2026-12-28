//! A stereo signal held back a fixed number of samples, to the bit.

/// A fixed delay of whole samples: what goes in comes out `len` samples
/// later, exactly — no filter, no rounding.
#[derive(Debug, Clone)]
pub(super) struct FrameDelay {
    buf: Box<[[f32; 2]]>,
    at: usize,
}

impl FrameDelay {
    /// A delay of `len` samples; zero passes straight through.
    pub(super) fn new(len: usize) -> Self {
        Self { buf: vec![[0.0; 2]; len].into_boxed_slice(), at: 0 }
    }

    pub(super) fn clear(&mut self) {
        self.buf.fill([0.0; 2]);
        self.at = 0;
    }

    /// One frame in, the frame `len` samples older out.
    #[inline]
    pub(super) fn next(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if self.buf.is_empty() {
            return frame;
        }
        let out = std::mem::replace(&mut self.buf[self.at], frame);
        self.at = if self.at + 1 == self.buf.len() { 0 } else { self.at + 1 };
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
}
