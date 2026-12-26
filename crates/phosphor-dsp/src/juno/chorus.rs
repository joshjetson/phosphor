//! The BBD chorus, which each Juno sweeps by its own table.

use super::{tanh_approx, TWO_PI};

// ── BBD chorus ──
//
// Two bucket-brigade lines swept in antiphase, which is where the stereo comes
// from. What each chorus button does — how fast, how deep, round which delay,
// how much of the dry signal is kept — differs between the two instruments,
// so each brings its own `ChorusTable` per button and the lines here are the
// same for both.

/// The shape the chorus clock is swept with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sweep {
    Triangle,
    Sine,
}

/// One chorus button's sweep and mix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ChorusTable {
    /// The sweep rate, Hz.
    pub(super) rate: f64,
    /// The delay the sweep is centred on, seconds.
    pub(super) centre: f64,
    /// How far either side of the centre it swings, seconds.
    pub(super) swing: f64,
    pub(super) shape: Sweep,
    /// Whether the right line swings against the left.
    pub(super) invert_r: bool,
    /// How much of the dry signal and of the delayed one reach each output.
    pub(super) dry: f32,
    pub(super) wet: f32,
    /// The lines' own hiss, as a peak level on the delayed signal. Zero for
    /// none, which skips it. The lines hiss while they carry sound and fall
    /// silent a line's length after it, so an idle track is silent: a DAW
    /// renders, freezes and meters on that.
    pub(super) hiss: f32,
}

#[derive(Debug, Clone)]
pub(super) struct BbdChorus {
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    write_pos: usize,
    pub(super) lfo_phase: f64,
    /// Counts samples for the hiss, so the same render hisses the same.
    hiss_seed: u64,
    /// Samples until the lines have emptied of the last sound in them.
    hiss_left: usize,
}

impl BbdChorus {
    pub(super) fn new(sr: f64) -> Self {
        let max_samples = (sr * 0.01) as usize + 2; // ~10ms max
        Self {
            delay_l: vec![0.0; max_samples],
            delay_r: vec![0.0; max_samples],
            write_pos: 0,
            lfo_phase: 0.0,
            hiss_seed: 0,
            hiss_left: 0,
        }
    }

    /// Empty both lines.
    ///
    /// Proportional to the lines' length — ten milliseconds of samples, a
    /// few hundred floats each — and called only when every sound is cut,
    /// never per sample, so it stays a plain fill rather than a cleverer
    /// scheme that would cost something on every sample instead.
    pub(super) fn clear(&mut self) {
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.hiss_left = 0;
    }

    /// One mono sample through the chorus with its buttons at `mode`: 0 off
    /// (the dry signal on both sides), then I, II and both, by the
    /// instrument's own three tables. Anything past both is both.
    pub(super) fn play(&mut self, input: f32, mode: usize, modes: &[ChorusTable; 3], sr: f64) -> (f32, f32) {
        match mode {
            0 => (input, input),
            mode => self.run(input, &modes[mode.min(3) - 1], sr),
        }
    }

    /// One mono sample through the lines swept as `table` says: (left, right).
    pub(super) fn run(&mut self, input: f32, table: &ChorusTable, sr: f64) -> (f32, f32) {
        // LFO
        self.lfo_phase += table.rate / sr;
        if self.lfo_phase >= 1.0 { self.lfo_phase -= 1.0; }
        let lfo = match table.shape {
            Sweep::Triangle => {
                if self.lfo_phase < 0.5 { 4.0 * self.lfo_phase - 1.0 } else { 3.0 - 4.0 * self.lfo_phase }
            }
            Sweep::Sine => (self.lfo_phase * TWO_PI).sin(),
        };

        let center = table.centre;
        let sweep = table.swing;

        let delay_l_time = center + lfo * sweep;
        let delay_r_time = if table.invert_r { center - lfo * sweep } else { center + lfo * sweep };

        // Write input (with subtle BBD saturation)
        let saturated = tanh_approx(input as f64 * 0.8) as f32;
        let len = self.delay_l.len();
        self.delay_l[self.write_pos] = saturated;
        self.delay_r[self.write_pos] = saturated;
        self.write_pos = (self.write_pos + 1) % len;

        // Read with linear interpolation
        let mut read_l = self.read_delay(&self.delay_l, delay_l_time, sr);
        let mut read_r = self.read_delay(&self.delay_r, delay_r_time, sr);

        if table.hiss > 0.0 {
            self.hiss_left = if input != 0.0 { len } else { self.hiss_left.saturating_sub(1) };
            if self.hiss_left > 0 {
                // Each line hisses on its own, so the two sides are uncorrelated.
                self.hiss_seed = self.hiss_seed.wrapping_add(2);
                read_l += table.hiss * crate::noise::white_noise(self.hiss_seed) as f32;
                read_r += table.hiss * crate::noise::white_noise(self.hiss_seed + 1) as f32;
            }
        }

        let out_l = input * table.dry + read_l * table.wet;
        let out_r = input * table.dry + read_r * table.wet;

        (out_l, out_r)
    }

    fn read_delay(&self, buf: &[f32], delay_secs: f64, sr: f64) -> f32 {
        let delay_samples = delay_secs * sr;
        let len = buf.len() as f64;
        let read_pos = self.write_pos as f64 - delay_samples - 1.0;
        let read_pos = ((read_pos % len) + len) % len;
        let idx0 = read_pos as usize % buf.len();
        let idx1 = (idx0 + 1) % buf.len();
        let frac = (read_pos - read_pos.floor()) as f32;
        buf[idx0] * (1.0 - frac) + buf[idx1] * frac
    }
}
