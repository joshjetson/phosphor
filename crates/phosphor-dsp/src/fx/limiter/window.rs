//! The ring of required gains the limiter's window slides over. The window
//! itself is the crate's [`crate::min_deque::MinDeque`].

/// Every sample's required gain, and the ceiling it was worked out
/// against, kept long enough to rebuild a style's window from and for the
/// belt to know what line each outgoing sample was held to.
#[derive(Debug, Clone)]
pub(super) struct GainRing {
    gain: Box<[f32]>,
    ceiling: Box<[f32]>,
    mask: usize,
}

impl GainRing {
    /// Room to look `depth` samples back.
    pub(super) fn new(depth: usize) -> Self {
        let capacity = (depth + 1).next_power_of_two();
        Self { gain: vec![1.0; capacity].into_boxed_slice(), ceiling: vec![1.0; capacity].into_boxed_slice(), mask: capacity - 1 }
    }

    /// How far back a read may reach.
    pub(super) fn depth(&self) -> usize {
        self.mask
    }

    /// Back to no reduction, every past ceiling `ceiling`.
    pub(super) fn clear(&mut self, ceiling: f32) {
        self.gain.fill(1.0);
        self.ceiling.fill(ceiling);
    }

    #[inline]
    pub(super) fn write(&mut self, index: u64, gain: f32, ceiling: f32) {
        let at = index as usize & self.mask;
        self.gain[at] = gain;
        self.ceiling[at] = ceiling;
    }

    #[inline]
    pub(super) fn gain(&self, index: u64) -> f32 {
        self.gain[index as usize & self.mask]
    }

    #[inline]
    pub(super) fn ceiling(&self, index: u64) -> f32 {
        self.ceiling[index as usize & self.mask]
    }
}
