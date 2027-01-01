//! A manual's busbars, summed by wheel rather than by key.
//!
//! On the instrument a held key connects wheels to busbars, and the drawbars
//! tap the busbars. Whatever is held, each wheel reaches the output through
//! one gain: the drawbars of the busbars it is connected to, as many times
//! as it is connected. So the signal is one dot product of the 91 wheels
//! with 91 gains, whether one key is down or sixty-one, and a key is nine
//! counts going up or down.
//!
//! The gains are kept exact. Each is worked afresh from whole-number counts
//! of connections — wheel by busbar — times the drawbars, never accumulated
//! by adding and taking away, so ten thousand presses leave a released key
//! at exactly nothing.
//!
//! A drawbar moved glides to its new gain across the next block, sample by
//! sample, so a bar pulled while a chord sounds does not click; a key
//! pressed mid-block sounds at its own sample.

use super::super::tonewheel::gears::WHEELS;
use super::super::tonewheel::Wheels;

/// `B` busbars' connections and the gains they come to. `B` is nine on a
/// manual; the pedals' contacts each act as a busbar of their own.
pub(crate) struct Busses<const B: usize> {
    /// How many held keys connect each wheel to each busbar.
    count: [[u8; WHEELS + 1]; B],
    /// Each busbar's drawbar gain.
    gain: [f32; B],
    /// How much of each wheel reaches a busbar at all (`curves::wheel_level`).
    level: Wheels,
    /// Each wheel's gain at the drawbars as they now are.
    target: Wheels,
    /// Each wheel's gain this sample: the target, or on its way there.
    live: Wheels,
    /// What a gliding gain moves each sample, and whether any is.
    step: Wheels,
    gliding: bool,
}

impl<const B: usize> Busses<B> {
    pub(crate) fn new(level: impl Fn(usize) -> f32) -> Self {
        let mut levels = [0.0; WHEELS + 1];
        for (n, slot) in levels.iter_mut().enumerate().skip(1) {
            *slot = level(n);
        }
        Self {
            count: [[0; WHEELS + 1]; B],
            gain: [0.0; B],
            level: levels,
            target: [0.0; WHEELS + 1],
            live: [0.0; WHEELS + 1],
            step: [0.0; WHEELS + 1],
            gliding: false,
        }
    }

    /// Wheel `w`'s gain from the counts and the drawbars, worked afresh.
    fn gain_of(&self, w: usize) -> f32 {
        self.level[w] * self.gain.iter().zip(&self.count).map(|(g, count)| g * f32::from(count[w])).sum::<f32>()
    }

    /// Re-work one wheel's gain after its counts changed. With the drawbars
    /// still, the live gain is the exact one; mid-glide it moves by the same
    /// amount, so the glide carries on from where it was, and the block's
    /// end makes it exact again.
    fn refresh(&mut self, w: usize) {
        let now = self.gain_of(w);
        if self.gliding {
            self.live[w] += now - self.target[w];
        } else {
            self.live[w] = now;
        }
        self.target[w] = now;
    }

    /// What one contact, wheel `w` on busbar `bus`, adds to the busbars'
    /// gain for that wheel: the key click moves each contact on its own.
    pub(crate) fn contact_gain(&self, bus: usize, w: usize) -> f32 {
        self.gain[bus] * self.level[w]
    }

    /// A key closes its contacts: `wheels[b]` onto busbar `b`.
    pub(crate) fn press(&mut self, wheels: &[u8; B]) {
        for (count, &w) in self.count.iter_mut().zip(wheels) {
            count[usize::from(w)] += 1;
        }
        for &w in wheels {
            self.refresh(usize::from(w));
        }
    }

    /// A key opens its contacts.
    pub(crate) fn release(&mut self, wheels: &[u8; B]) {
        for (count, &w) in self.count.iter_mut().zip(wheels) {
            count[usize::from(w)] = count[usize::from(w)].saturating_sub(1);
        }
        for &w in wheels {
            self.refresh(usize::from(w));
        }
    }

    /// Every key up at once.
    pub(crate) fn clear(&mut self) {
        self.count = [[0; WHEELS + 1]; B];
        self.target = [0.0; WHEELS + 1];
        self.live = [0.0; WHEELS + 1];
        self.gliding = false;
    }

    /// The drawbars for this block, gliding there over `frames` samples if
    /// they moved. Ninety-one wheels by `B` busbars, only when they moved.
    pub(crate) fn set_gains(&mut self, gains: [f32; B], frames: usize) {
        if gains == self.gain {
            return;
        }
        self.gain = gains;
        let per_sample = 1.0 / frames.max(1) as f32;
        for w in 1..=WHEELS {
            self.target[w] = self.gain_of(w);
            self.step[w] = (self.target[w] - self.live[w]) * per_sample;
        }
        self.gliding = true;
    }

    /// One sample of a glide. Nothing when the drawbars are still.
    #[inline]
    pub(crate) fn glide(&mut self) {
        if self.gliding {
            for (live, step) in self.live.iter_mut().zip(&self.step) {
                *live += step;
            }
        }
    }

    /// Whether nothing reaches the busbars: no gain on any wheel and none
    /// on its way. With every key up, drawbars moved in a rest glide from
    /// nothing to nothing.
    pub(crate) fn is_silent(&self) -> bool {
        !self.gliding && self.live.iter().all(|&g| g == 0.0)
    }

    /// The end of a block: a glide arrives exactly where it was going.
    pub(crate) fn end_block(&mut self) {
        if self.gliding {
            self.live = self.target;
            self.gliding = false;
        }
    }

    /// The busbars' signal this sample: every wheel times its gain.
    ///
    /// Four running sums rather than one, so the adds do not each wait on
    /// the one before (see `oversample::dot`), over 92 slots — 23 groups of
    /// four, the silent slot 0 included. Plain multiplies and adds, not
    /// `mul_add`: four lanes of those are one vector instruction on every
    /// processor, where a fused multiply-add is a library call on an x86
    /// built without FMA.
    #[inline]
    pub(crate) fn play(&self, wheels: &Wheels) -> f32 {
        let (gains, _) = self.live.as_chunks::<4>();
        let (signals, _) = wheels.as_chunks::<4>();
        let mut sums = [0.0f32; 4];
        for (g, s) in gains.iter().zip(signals) {
            for lane in 0..4 {
                sums[lane] += g[lane] * s[lane];
            }
        }
        (sums[0] + sums[1]) + (sums[2] + sums[3])
    }
}

const _: () = assert!((WHEELS + 1).is_multiple_of(4), "the dot product reads the wheels in fours");
