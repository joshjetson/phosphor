//! The audio setup card's test tone: a steady sine on both speakers, so a
//! player can tell the output works — and which way round it is — before
//! anything in the song makes a sound.

/// A 440 Hz sine at −18 dBFS: plainly audible, nowhere near loud.
const HZ: f64 = 440.0;
const LEVEL: f32 = 0.125;

#[derive(Debug, Default)]
pub(super) struct TestTone {
    /// Where in the cycle the next sample is, 0..1.
    phase: f64,
}

impl TestTone {
    /// Add one block of the tone into interleaved stereo `output`.
    pub(super) fn add(&mut self, output: &mut [f32], sample_rate: u32) {
        let step = HZ / f64::from(sample_rate.max(1));
        for frame in output.as_chunks_mut::<2>().0 {
            let s = (self.phase * std::f64::consts::TAU).sin() as f32 * LEVEL;
            frame[0] += s;
            frame[1] += s;
            self.phase = (self.phase + step).fract();
        }
    }
}
