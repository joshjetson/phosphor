//! The comb filter: the signal and itself a period of the comb's pitch
//! later, fed back.
//!
//! Plus feeds back as it comes, ringing at the pitch and its harmonics;
//! minus feeds back inverted, ringing at the odd harmonics of half the
//! pitch — an octave down and hollow. The resonance is the feedback, held
//! short of one so the comb can never run away, and the input is scaled to
//! keep a noise's power the same at every resonance.
//!
//! The delay is read between its samples in a straight line. In a loop
//! that is a gentle cut of the top, round by round, as a struck string or
//! a real tube loses its highs — the comb is tuned exactly all the same.

/// The highest feedback the resonance reaches.
pub const FEEDBACK_MAX: f64 = 0.97;

/// The lowest pitch the comb is tuned to, which sizes its line.
pub const LOWEST_HZ: f64 = 20.0;

/// How long a line is at `sample_rate`: the lowest pitch's period, and
/// room for the read's two points.
fn line_len(sample_rate: f64) -> usize {
    (sample_rate / LOWEST_HZ).ceil() as usize + 4
}

/// The delay, in samples, a line `len` long can hold: one at least, and
/// short of its length by the read's two points.
fn reach(delay: f64, len: usize) -> f64 {
    delay.clamp(1.0, len.saturating_sub(3).max(1) as f64)
}

/// The delay a comb tuned to `hz` runs at `sample_rate`, as its line holds
/// it.
#[must_use]
pub fn delay_for(hz: f64, sample_rate: f64) -> f64 {
    reach(sample_rate / hz.max(1.0), line_len(sample_rate))
}

/// The comb's response at `hz`, `delay` samples long and feeding back by
/// `feedback`: the loop exactly as [`Comb::tick`] runs it, its read between
/// two samples included.
#[must_use]
pub fn response(hz: f64, delay: f64, feedback: f64, sample_rate: f64) -> (f64, f64) {
    let back = delay - 1.0;
    let whole = back.floor();
    let frac = back - whole;
    let w = std::f64::consts::TAU * hz / sample_rate;
    // The read: (1 − frac) of the sample `whole + 1` back and `frac` of the
    // one before it.
    let late = |m: f64, share: f64| ((-w * m).cos() * share, (-w * m).sin() * share);
    let (a, b) = (late(whole + 1.0, 1.0 - frac), late(whole + 2.0, frac));
    let below = (1.0 - feedback * (a.0 + b.0), -feedback * (a.1 + b.1));
    let gain = (1.0 - feedback * feedback).sqrt();
    let size = below.0 * below.0 + below.1 * below.1;
    (gain * below.0 / size, -gain * below.1 / size)
}

/// One channel's delay line.
#[derive(Debug, Clone, Default)]
pub struct Comb {
    line: Vec<f32>,
    write: usize,
}

impl Comb {
    /// The line sized for the lowest pitch at `sample_rate`. Called where
    /// the instrument is started, never on the audio thread.
    pub fn prepare(&mut self, sample_rate: f64) {
        self.line = vec![0.0; line_len(sample_rate)];
        self.write = 0;
    }

    /// Nothing left ringing.
    pub fn clear(&mut self) {
        self.line.iter_mut().for_each(|s| *s = 0.0);
        self.write = 0;
    }

    /// One sample through a comb `delay` samples long, feeding back by
    /// `feedback` (−1..1, minus for the inverted comb).
    #[inline]
    pub fn tick(&mut self, x: f64, delay: f64, feedback: f64) -> f64 {
        let len = self.line.len();
        if len == 0 {
            return x;
        }
        // The newest sample in the line is the last output, one sample
        // back: a delay of `d` is `d − 1` behind it.
        let back = reach(delay, len) - 1.0;
        let whole = back as usize;
        let frac = back - whole as f64;
        let at = |back: usize| f64::from(self.line[(self.write + len - back) % len]);
        let late = at(whole) + (at(whole + 1) - at(whole)) * frac;
        let y = x * (1.0 - feedback * feedback).sqrt() + feedback * late;
        self.write = (self.write + 1) % len;
        self.line[self.write] = y as f32;
        y
    }
}
