//! One pad's own sound, beside an instrument's mix: what a compressor on
//! another track keys off when the player picks "kick" on a drum track
//! rather than the whole drum track.
//!
//! An instrument with pads — the drum rack, the sampler — renders its mix
//! as always and, when it is handed a [`PadTaps`] asking for some pads,
//! also adds each asked-for pad's voices into that pad's own buffer. The
//! host owns the buffers and sizes them off the audio thread; the
//! instrument only adds into them. A pad nobody asks for costs nothing, and
//! an instrument nobody asks for is rendered exactly as it always was.
//!
//! A tap is a range of keys rather than one note, because a sampler in
//! keys mode plays one sound across a zone: keying off that sound is
//! keying off every key of the zone. A drum pad is a range of one.

/// The most pads one instrument renders on their own at once. Sixteen
/// compressors keyed off sixteen different pads of one kit is more than any
/// song asks for; a seventeenth falls back to its own track's sound.
pub const MAX_PAD_TAPS: usize = 16;

/// The keys one tap covers, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PadRange {
    pub lo: u8,
    pub hi: u8,
}

impl PadRange {
    /// One key: a drum pad, a sampler pad.
    #[must_use]
    pub const fn note(note: u8) -> Self {
        Self { lo: note, hi: note }
    }

    /// The keys `lo..=hi`, put in order and kept to MIDI's 128.
    #[must_use]
    pub fn span(lo: u8, hi: u8) -> Self {
        Self { lo: lo.min(hi).min(127), hi: hi.max(lo).min(127) }
    }

    #[must_use]
    pub const fn contains(self, note: u8) -> bool {
        self.lo <= note && note <= self.hi
    }

    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        self.lo <= other.hi && other.lo <= self.hi
    }
}

/// The pads asked for this block, and a buffer pair each.
///
/// Every buffer is made in [`PadTaps::new`], off the audio thread; nothing
/// here allocates afterwards. Which key belongs to which tap is a 128-entry
/// table, so an instrument finds a voice's tap in one lookup per sample.
pub struct PadTaps {
    ranges: [PadRange; MAX_PAD_TAPS],
    len: usize,
    /// Tap number plus one for each key; zero is no tap.
    by_key: [u8; 128],
    left: Vec<f32>,
    right: Vec<f32>,
    /// Frames a buffer holds: the engine's largest block.
    block: usize,
    /// Frames this block, and where in it the instrument is rendering —
    /// a track whose LFOs step its instrument renders a block in pieces.
    frames: usize,
    offset: usize,
}

impl PadTaps {
    /// Room for [`MAX_PAD_TAPS`] taps of up to `block` frames each.
    #[must_use]
    pub fn new(block: usize) -> Self {
        Self {
            ranges: [PadRange::note(0); MAX_PAD_TAPS],
            len: 0,
            by_key: [0; 128],
            left: vec![0.0; MAX_PAD_TAPS * block],
            right: vec![0.0; MAX_PAD_TAPS * block],
            block,
            frames: 0,
            offset: 0,
        }
    }

    /// The largest block a tap can carry.
    #[must_use]
    pub fn block(&self) -> usize {
        self.block
    }

    /// Whether any pad is asked for.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Forget every pad asked for: the host asks again each block.
    pub fn clear(&mut self) {
        for range in &self.ranges[..self.len] {
            self.by_key[usize::from(range.lo)..=usize::from(range.hi)].fill(0);
        }
        self.len = 0;
    }

    /// The tap for `range`: the one already asked for, or a new one.
    /// `None` when every tap is taken, or when `range` overlaps a
    /// different range already asked for — a key can feed one tap only.
    pub fn want(&mut self, range: PadRange) -> Option<usize> {
        let range = PadRange::span(range.lo, range.hi);
        if let Some(at) = self.ranges[..self.len].iter().position(|r| *r == range) {
            return Some(at);
        }
        if self.len == MAX_PAD_TAPS || self.ranges[..self.len].iter().any(|r| r.overlaps(range)) {
            return None;
        }
        let at = self.len;
        self.ranges[at] = range;
        self.len += 1;
        self.by_key[usize::from(range.lo)..=usize::from(range.hi)].fill(at as u8 + 1);
        Some(at)
    }

    /// A block of `frames` begins: every asked-for tap silent, rendering
    /// from its start. Frames past [`PadTaps::block`] are not carried —
    /// the host refuses a pad key for a block that long.
    pub fn begin(&mut self, frames: usize) {
        self.frames = frames.min(self.block);
        self.offset = 0;
        for tap in 0..self.len {
            let at = tap * self.block;
            self.left[at..at + self.frames].fill(0.0);
            self.right[at..at + self.frames].fill(0.0);
        }
    }

    /// The instrument is about to render the piece of the block starting
    /// `offset` frames in: its frame `i` is the block's `offset + i`.
    pub fn seek(&mut self, offset: usize) {
        self.offset = offset;
    }

    /// The tap key `note` feeds, if any.
    #[inline]
    #[must_use]
    pub fn tap_of(&self, note: u8) -> Option<usize> {
        match self.by_key.get(usize::from(note)).copied() {
            Some(0) | None => None,
            Some(tap) => Some(usize::from(tap) - 1),
        }
    }

    /// Add one frame of a voice into tap `tap`, at frame `i` of the piece
    /// being rendered.
    #[inline]
    pub fn add(&mut self, tap: usize, i: usize, left: f32, right: f32) {
        let frame = self.offset + i;
        if tap < self.len && frame < self.frames {
            let at = tap * self.block + frame;
            self.left[at] += left;
            self.right[at] += right;
        }
    }

    /// Scale `frames` frames of every tap from the piece's start by
    /// `gain`: an instrument's output stage, applied to its pads as to its
    /// mix.
    pub fn scale(&mut self, frames: usize, gain: f32) {
        let end = (self.offset + frames).min(self.frames);
        for tap in 0..self.len {
            let at = tap * self.block;
            for s in &mut self.left[at + self.offset.min(end)..at + end] {
                *s *= gain;
            }
            for s in &mut self.right[at + self.offset.min(end)..at + end] {
                *s *= gain;
            }
        }
    }

    /// Tap `tap`'s sound this block, left and right.
    #[must_use]
    pub fn tap(&self, tap: usize) -> (&[f32], &[f32]) {
        let at = tap.min(MAX_PAD_TAPS - 1) * self.block;
        (&self.left[at..at + self.frames], &self.right[at..at + self.frames])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key finds its tap in the table, and a cleared set forgets it.
    #[test]
    fn keys_find_their_tap_and_clear_forgets_them() {
        let mut taps = PadTaps::new(8);
        assert_eq!(taps.want(PadRange::note(36)), Some(0));
        assert_eq!(taps.want(PadRange::span(60, 64)), Some(1));
        assert_eq!(taps.want(PadRange::note(36)), Some(0), "the same pad twice is one tap");
        assert_eq!(taps.tap_of(36), Some(0));
        assert_eq!(taps.tap_of(62), Some(1));
        assert_eq!(taps.tap_of(38), None);
        assert_eq!(taps.want(PadRange::note(62)), None, "a key feeds one tap only");
        taps.clear();
        assert!(taps.is_empty());
        assert_eq!(taps.tap_of(36), None);
    }

    /// Sixteen pads, and no more.
    #[test]
    fn a_seventeenth_pad_is_refused() {
        let mut taps = PadTaps::new(4);
        for n in 0..MAX_PAD_TAPS as u8 {
            assert_eq!(taps.want(PadRange::note(n)), Some(usize::from(n)));
        }
        assert_eq!(taps.want(PadRange::note(100)), None);
    }

    /// What a voice adds lands at the block's frame, pieces included, and
    /// a new block starts silent.
    #[test]
    fn adds_land_where_the_piece_is() {
        let mut taps = PadTaps::new(8);
        let kick = taps.want(PadRange::note(36)).unwrap();
        taps.begin(8);
        taps.add(kick, 1, 0.5, 0.25);
        taps.seek(4);
        taps.add(kick, 1, 1.0, 1.0);
        taps.scale(4, 0.5);
        let (l, r) = taps.tap(kick);
        assert_eq!(l, &[0.0, 0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0]);
        assert_eq!(r[1], 0.25);
        taps.begin(8);
        assert!(taps.tap(kick).0.iter().all(|s| *s == 0.0));
    }
}
