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

/// Where an instrument's output coupling puts its corner: the house's
/// 12 Hz, where the Juno's coupling and the Prophet-6's and the TEO-5's
/// blockers already sit. 0.4 dB down at a bass guitar's low E, and an
/// offset is gone within a twentieth of a second of appearing.
const OUTPUT_HZ: f64 = 12.0;

/// Once its input has gone silent, a coupling whose memory is below this —
/// −100 dB — is let go of: an instrument that has stopped is silent rather
/// than discharging a capacitor nobody can hear for the next second, and a
/// long tail never reaches denormal arithmetic.
const OUTPUT_FLOOR: f64 = 1.0e-5;

/// The capacitor an instrument's output leaves through, both channels.
///
/// Every hardware instrument modelled here has one, and a model that leaves
/// it out hands the mixer whatever offset its voices sum to: a pulse wave's
/// duty, a DX7 operator's feedback, a filter's bias. Nobody hears an offset,
/// but every stage after the instrument spends headroom on it, and a note
/// that starts or stops on one is a thump.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Coupling {
    channels: [DcBlock; 2],
    coefficient: f64,
}

impl Coupling {
    pub(crate) fn new(sample_rate: f64) -> Self {
        Self { channels: [DcBlock::new(); 2], coefficient: DcBlock::coefficient(OUTPUT_HZ, sample_rate) }
    }

    /// One sample of `channel`, 0 or 1.
    ///
    /// The letting go is decided sample by sample rather than once a block,
    /// so a render is the same in blocks of one as in blocks of a thousand.
    #[inline]
    pub(crate) fn tick(&mut self, channel: usize, x: f32) -> f32 {
        let blocker = &mut self.channels[channel];
        let y = blocker.tick(f64::from(x), self.coefficient);
        if x == 0.0 && y.abs() < OUTPUT_FLOOR {
            blocker.reset();
            return 0.0;
        }
        y as f32
    }

    pub(crate) fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.reset();
        }
    }
}
