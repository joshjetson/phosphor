//! Sound an instrument sends on to the song's returns itself.
//!
//! An instrument that plays several things at once — a Dream Synth patch
//! whose layers each have their own sends — feeds a return with part of
//! what it plays, at a level of that part's own: the pad into the reverb,
//! the bass dry. It writes those feeds here, one stereo pair a return slot,
//! and the mixer adds each into its return with the track's fader, mute and
//! solo on top, the way a track's own sends go.
//!
//! Real-time: the buffers are sized in [`SendFeeds::size`], off the audio
//! thread, and a block only writes into them.

/// How many returns a feed can reach: the mixer's own bound on returns.
pub const SEND_SLOTS: usize = 8;

/// One block's feeds into the returns, a stereo pair a return slot, and
/// which of them were written this block.
#[derive(Debug, Default)]
pub struct SendFeeds {
    left: [Vec<f32>; SEND_SLOTS],
    right: [Vec<f32>; SEND_SLOTS],
    /// The slots written since [`SendFeeds::begin`], a bit a slot.
    fed: u8,
    /// The block's length.
    frames: usize,
}

impl SendFeeds {
    /// Room for blocks up to `max_frames`, in every slot. Off the audio
    /// thread.
    pub fn size(&mut self, max_frames: usize) {
        for side in [&mut self.left, &mut self.right] {
            for buffer in side.iter_mut() {
                *buffer = vec![0.0; max_frames];
            }
        }
        self.fed = 0;
    }

    /// A new block of `frames`: nothing fed yet.
    pub fn begin(&mut self, frames: usize) {
        self.fed = 0;
        self.frames = frames.min(self.left[0].len());
    }

    /// The slots fed this block, a bit a slot.
    #[must_use]
    pub fn fed(&self) -> u8 {
        self.fed
    }

    /// Add `left` and `right` into slot `slot` at a gain gliding from
    /// `from` to `to` across the block, so a send turned while a chord rings
    /// never clicks. The first add of a block writes over what the last
    /// block left. A slot past the end, or a gain of nothing at both ends,
    /// adds nothing.
    pub fn add(&mut self, slot: usize, left: &[f32], right: &[f32], from: f32, to: f32) {
        if slot >= SEND_SLOTS || (from <= 0.0 && to <= 0.0) {
            return;
        }
        let frames = self.frames.min(left.len()).min(right.len());
        let bit = 1u8 << slot;
        if self.fed & bit == 0 {
            self.left[slot][..self.frames].fill(0.0);
            self.right[slot][..self.frames].fill(0.0);
            self.fed |= bit;
        }
        let step = (to - from) / frames.max(1) as f32;
        let (out_l, out_r) = (&mut self.left[slot], &mut self.right[slot]);
        for i in 0..frames {
            let g = from + step * (i + 1) as f32;
            out_l[i] += left[i] * g;
            out_r[i] += right[i] * g;
        }
    }

    /// Everything another set of feeds holds this block, at a gain that
    /// goes from `from` to `to` across it: a patch ringing out, fading.
    pub fn add_feeds(&mut self, other: &Self, from: f32, to: f32) {
        for slot in (0..SEND_SLOTS).filter(|s| other.fed & (1 << s) != 0) {
            let frames = other.frames;
            self.add(slot, &other.left[slot][..frames], &other.right[slot][..frames], from, to);
        }
    }

    /// What slot `slot` was fed this block, when it was.
    #[must_use]
    pub fn feed(&self, slot: usize) -> Option<(&[f32], &[f32])> {
        (slot < SEND_SLOTS && self.fed & (1 << slot) != 0)
            .then(|| (&self.left[slot][..self.frames], &self.right[slot][..self.frames]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A feed is what was added, at its gains; a slot not fed is none.
    #[test]
    fn feeds_add_and_start_each_block_afresh() {
        let mut feeds = SendFeeds::default();
        feeds.size(4);
        feeds.begin(4);
        feeds.add(2, &[1.0; 4], &[2.0; 4], 0.5, 0.5);
        feeds.add(2, &[1.0; 4], &[2.0; 4], 0.5, 0.5);
        assert_eq!(feeds.fed(), 1 << 2);
        assert_eq!(feeds.feed(2).unwrap().0, &[1.0; 4]);
        assert_eq!(feeds.feed(2).unwrap().1, &[2.0; 4]);
        assert!(feeds.feed(1).is_none());
        feeds.add(3, &[1.0; 4], &[1.0; 4], 0.0, 0.0);
        assert!(feeds.feed(3).is_none(), "a send at nothing fed its slot");
        feeds.begin(4);
        assert!(feeds.feed(2).is_none());
        feeds.add(2, &[1.0; 4], &[1.0; 4], 0.0, 1.0);
        assert_eq!(feeds.feed(2).unwrap().0, &[0.25, 0.5, 0.75, 1.0], "the ramp ends where it was going");
    }
}
