//! The dry path: the input read back at exactly a mode's latency, through
//! the same way out of the inner rate the wet takes, so at no shift the two
//! are the same signal and a half mix is the input twice in time, never a
//! slap. While a change of mode crosses over, the mode leaving keeps its
//! own dry beside the new one's.

use crate::oversample::Decimator;

use super::params::Mode;
use super::ring::Ring;

/// The dry path for the mode sounding and the one leaving.
pub(super) struct Dry {
    /// Inner samples behind the write head each mode's dry is read.
    behind: [u64; 3],
    now: [Decimator; 2],
    leaving: [Decimator; 2],
}

impl Dry {
    /// A dry path whose modes read `behind` inner samples late.
    pub(super) fn new(behind: [u64; 3]) -> Self {
        Self { behind, now: [Decimator::new(); 2], leaving: [Decimator::new(); 2] }
    }

    /// Silence in both ways out.
    pub(super) fn clear(&mut self) {
        self.now = [Decimator::new(); 2];
        self.leaving = [Decimator::new(); 2];
    }

    /// A change to `mode`: the dry sounding now becomes the leaving one,
    /// and the new one's way out is filled with its own history so it
    /// starts mid-signal rather than from silence. Call before the next
    /// frame goes into `input`.
    pub(super) fn change(&mut self, input: &Ring, mode: Mode) {
        self.leaving = self.now;
        self.now = [Decimator::new(); 2];
        let last = input.written() as i64 - self.behind[mode as usize] as i64 - 2;
        for k in (0..16).rev() {
            let first = last - 2 * k;
            for (c, down) in self.now.iter_mut().enumerate() {
                down.downsample(input.at(c, first), input.at(c, first + 1));
            }
        }
    }

    /// One frame of `mode`'s dry, the newest frame already in `input`.
    #[inline]
    pub(super) fn now(&mut self, input: &Ring, mode: Mode) -> [f64; 2] {
        read(input, self.behind[mode as usize], &mut self.now)
    }

    /// One frame of the leaving `mode`'s dry.
    #[inline]
    pub(super) fn leaving(&mut self, input: &Ring, mode: Mode) -> [f64; 2] {
        read(input, self.behind[mode as usize], &mut self.leaving)
    }
}

/// The input `behind` inner samples late, brought down to the session's
/// rate.
#[inline]
fn read(input: &Ring, behind: u64, down: &mut [Decimator; 2]) -> [f64; 2] {
    let first = input.written() as i64 - behind as i64 - 2;
    [0, 1].map(|c| down[c].downsample(input.at(c, first), input.at(c, first + 1)))
}
