//! The one-pole DC blocker an analog output stage is capacitor-coupled
//! through: a zero at DC and a pole just inside it.
//!
//! Moved here out of the Prophet-6, the TEO-5 and the Little Phatty, which
//! each carried the same one, so all three render bit for bit as they did.
//! (The delay and the tape keep their own: theirs flush their memory to zero
//! as they go, which is a different sound in the last bits.)

/// The blocker's memory. Its coefficient is the caller's, worked once from
/// the sample rate by [`DcBlock::coefficient`], so the corner is the same
/// frequency at every rate. The memory is open to the crate so an
/// instrument's tests can prove a reset leaves none behind.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DcBlock {
    pub(crate) x1: f64,
    pub(crate) y1: f64,
}

impl DcBlock {
    pub(crate) const fn new() -> Self {
        Self { x1: 0.0, y1: 0.0 }
    }

    /// The pole for a corner at `hz`, at `sr`.
    #[must_use]
    pub(crate) fn coefficient(hz: f64, sr: f64) -> f64 {
        (-std::f64::consts::TAU * hz / sr).exp()
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f64, coefficient: f64) -> f64 {
        let y = x - self.x1 + coefficient * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub(crate) fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    /// Zero whichever memory has decayed below `floor`, for a blocker that
    /// runs on silence: called now and then, not per sample.
    pub(crate) fn flush_below(&mut self, floor: f64) {
        for memory in [&mut self.x1, &mut self.y1] {
            if memory.abs() < floor {
                *memory = 0.0;
            }
        }
    }
}
