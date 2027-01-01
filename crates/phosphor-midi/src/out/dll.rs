//! When a block really starts, with the scheduler's jitter filtered out.
//!
//! The audio callback reads the clock as it begins, but it begins whenever
//! the operating system gets round to it: a millisecond or two either way
//! of the steady pace the sound card actually plays at. Stamping MIDI with
//! that raw reading would put the same jitter on every note and every clock
//! tick sent to hardware — a drum machine following such a clock wobbles.
//!
//! The sound card's own pace is steady, so the true start of each block lies
//! on a straight line through the readings. A delay-locked loop (Fons
//! Adriaensen, "Using a DLL to filter time", 2005) follows that line: it
//! predicts each block's start from the last and the pace, and moves both a
//! little towards each reading. The prediction is what the block is stamped
//! with. A reading far from the prediction — a device that stalled, the
//! silent clock taking over — starts the loop again from that reading.

/// How quickly the loop follows a change of pace, in hertz. Slow enough to
/// iron out a scheduler's jitter over tens of blocks; fast enough to settle
/// within a second or so of a start.
const BANDWIDTH: f64 = 0.5;

/// A reading this far from the prediction is a break, not jitter.
const BREAK_US: f64 = 40_000.0;

/// The loop's two gains — on the phase and on the pace — for a bandwidth
/// of `hz` when it is read every `step` seconds, damped as Adriaensen
/// gives them, so a change is followed without ringing. Shared with the
/// clock in's loop ([`crate::clock_in::tick_clock`]), which reads once a
/// tick.
pub(crate) fn gains(hz: f64, step: f64) -> (f64, f64) {
    let omega = 2.0 * std::f64::consts::PI * hz * step;
    (std::f64::consts::SQRT_2 * omega, omega * omega)
}

/// The loop.
#[derive(Debug, Clone, Copy, Default)]
pub struct BlockClock {
    /// When the next block is predicted to start, in microseconds.
    next: f64,
    /// Microseconds per frame, as the loop has learned it.
    per_frame: f64,
    running: bool,
}

impl BlockClock {
    /// A block of `frames` frames at `sample_rate` began; the clock read
    /// `now`. Answers when it really began, filtered.
    pub fn block(&mut self, now: u64, frames: usize, sample_rate: u32) -> u64 {
        let now = now as f64;
        let nominal = 1e6 / f64::from(sample_rate.max(1));
        let frames = frames.max(1) as f64;
        let error = now - self.next;
        if !self.running || error.abs() > BREAK_US {
            self.running = true;
            self.per_frame = nominal;
            self.next = now + frames * self.per_frame;
            return now as u64;
        }
        let start = self.next;
        let (b, c) = gains(BANDWIDTH, frames * self.per_frame / 1e6);
        self.next += b * error + frames * self.per_frame;
        // The pace may only learn so far from nominal: a sound card's
        // crystal is within a fraction of a percent.
        self.per_frame = (self.per_frame + c * error / frames).clamp(nominal * 0.98, nominal * 1.02);
        start.max(0.0) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cheap repeatable noise in -1..1.
    fn noise(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*seed >> 33) as f64 / (1u64 << 31) as f64) - 1.0
    }

    /// Blocks every 512 frames at 48 kHz, each callback up to 2 ms late at
    /// random: the stamps come out within a few tens of microseconds of the
    /// true pace once the loop has settled.
    #[test]
    fn scheduler_jitter_is_filtered_out() {
        let mut clock = BlockClock::default();
        let mut seed = 7;
        let period = 512.0 * 1e6 / 48_000.0;
        let mut stamps = Vec::new();
        for i in 0..2000 {
            let truth = 1_000_000.0 + i as f64 * period;
            let late = (noise(&mut seed) + 1.0) * 1_000.0;
            stamps.push(clock.block((truth + late) as u64, 512, 48_000) as f64);
        }
        let worst = stamps[500..]
            .windows(2)
            .map(|w| (w[1] - w[0] - period).abs())
            .fold(0.0f64, f64::max);
        assert!(worst < 50.0, "block-to-block stamp error {worst:.1} us");
    }

    #[test]
    fn a_stall_starts_the_loop_again() {
        let mut clock = BlockClock::default();
        let period = 256.0 * 1e6 / 44_100.0;
        for i in 0..100 {
            clock.block((i as f64 * period) as u64, 256, 44_100);
        }
        let after = 5_000_000;
        assert_eq!(clock.block(after, 256, 44_100), after);
    }
}
