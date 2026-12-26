//! The BBD chorus.

use super::{tanh_approx, TWO_PI};

// ── BBD chorus ──
//
// Two bucket-brigade lines swept in antiphase, which is where the stereo comes
// from. Rates and delay ranges are measured off a Juno-60: 0.513 Hz and
// 0.863 Hz for the two switches, and 9.75 Hz when both are down, where the
// sweep narrows to 3.3-3.7 ms and turns into a vibrato.

#[derive(Debug, Clone)]
pub(super) struct BbdChorus {
    pub(super) delay_l: Vec<f32>,
    pub(super) delay_r: Vec<f32>,
    write_pos: usize,
    pub(super) lfo_phase: f64,
}

/// (rate Hz, min delay s, max delay s, invert the right channel).
pub(super) fn chorus_mode(mode: u8) -> (f64, f64, f64, bool) {
    match mode {
        1 => (0.513, 0.00166, 0.00535, true),
        2 => (0.863, 0.00166, 0.00535, true),
        _ => (9.75, 0.0033, 0.0037, false),
    }
}

impl BbdChorus {
    pub(super) fn new(sr: f64) -> Self {
        let max_samples = (sr * 0.01) as usize + 2; // ~10ms max
        Self {
            delay_l: vec![0.0; max_samples],
            delay_r: vec![0.0; max_samples],
            write_pos: 0,
            lfo_phase: 0.0,
        }
    }

    /// Process mono input, return (left, right) stereo output.
    pub(super) fn process(&mut self, input: f32, mode: u8, sr: f64) -> (f32, f32) {
        if mode == 0 { return (input, input); } // bypass

        let (rate, min_delay, max_delay, invert_r) = chorus_mode(mode);

        // LFO
        self.lfo_phase += rate / sr;
        if self.lfo_phase >= 1.0 { self.lfo_phase -= 1.0; }
        let lfo = if mode <= 2 {
            // Triangle
            if self.lfo_phase < 0.5 { 4.0 * self.lfo_phase - 1.0 } else { 3.0 - 4.0 * self.lfo_phase }
        } else {
            // Sine-like for I+II
            (self.lfo_phase * TWO_PI).sin()
        };

        let center = (min_delay + max_delay) / 2.0;
        let sweep = (max_delay - min_delay) / 2.0;

        let delay_l_time = center + lfo * sweep;
        let delay_r_time = if invert_r { center - lfo * sweep } else { center + lfo * sweep };

        // Write input (with subtle BBD saturation)
        let saturated = tanh_approx(input as f64 * 0.8) as f32;
        let len = self.delay_l.len();
        self.delay_l[self.write_pos] = saturated;
        self.delay_r[self.write_pos] = saturated;
        self.write_pos = (self.write_pos + 1) % len;

        // Read with linear interpolation
        let read_l = self.read_delay(&self.delay_l, delay_l_time, sr);
        let read_r = self.read_delay(&self.delay_r, delay_r_time, sr);

        // 50/50 wet/dry mix
        let out_l = input * 0.5 + read_l * 0.5;
        let out_r = input * 0.5 + read_r * 0.5;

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
