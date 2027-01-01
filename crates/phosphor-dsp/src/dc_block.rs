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

    /// Whether the memory is empty: silence in is silence out.
    pub(crate) fn is_silent(&self) -> bool {
        self.x1 == 0.0 && self.y1 == 0.0
    }

    /// After a sample of input `x`: a blocker fed silence whose memory has
    /// fallen under [`crate::filter::LET_GO`] is emptied, sample by sample
    /// as the filters' `let_go` is.
    #[inline]
    pub(crate) fn let_go(&mut self, x: f64) {
        if x == 0.0 && self.x1 == 0.0 && self.y1.abs() < crate::filter::LET_GO {
            self.y1 = 0.0;
        }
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

/// Where an instrument's output coupling puts its corner: 5 Hz, low enough
/// for an 808's sub — 0.12 dB down at 30 Hz, where the 12 Hz the blockers
/// after a distortion use took 0.64 dB and a good deal of phase — and still
/// enough that an offset falls to a twentieth of itself within a tenth of
/// a second of appearing.
pub(crate) const OUTPUT_HZ: f64 = 5.0;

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

    /// Whether both sides have let go.
    pub(crate) fn is_silent(&self) -> bool {
        self.channels.iter().all(DcBlock::is_silent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level a sine at `hz` comes out at, in dB, once the coupling has
    /// settled.
    fn loss_db(hz: f64) -> f64 {
        let sr = 48_000.0;
        let mut coupling = Coupling::new(sr);
        let (mut inside, mut outside) = (0.0f64, 0.0f64);
        for n in 0..(sr as usize * 4) {
            let x = (std::f64::consts::TAU * hz * n as f64 / sr).sin() as f32;
            let y = coupling.tick(0, x);
            if n >= sr as usize * 2 {
                inside += f64::from(x) * f64::from(x);
                outside += f64::from(y) * f64::from(y);
            }
        }
        10.0 * (outside / inside).log10()
    }

    /// An 808's sub keeps its level: measured through the coupling, 30 Hz
    /// loses about 0.12 dB, 40 Hz 0.07 and 55 Hz 0.04 — a 12 Hz corner took
    /// 0.64, 0.37 and 0.20.
    #[test]
    fn a_sub_bass_passes_the_coupling() {
        for (hz, most) in [(30.0, 0.13), (40.0, 0.08), (55.0, 0.045)] {
            let loss = -loss_db(hz);
            assert!(loss > 0.0 && loss < most, "{hz} Hz loses {loss:.3} dB");
        }
    }

    /// A steady offset is gone: a constant in, silence out.
    #[test]
    fn an_offset_does_not_pass() {
        let mut coupling = Coupling::new(48_000.0);
        let mut y = 1.0f32;
        for _ in 0..48_000 {
            y = coupling.tick(0, 0.5);
        }
        assert!(y.abs() < 1.0e-6, "{y} of a 0.5 offset is left after a second");
    }
}
