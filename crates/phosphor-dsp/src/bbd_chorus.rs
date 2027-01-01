//! The BBD chorus, which each instrument sweeps by its own table: both
//! Junos, and the CS-80's chorus and tremolo.
//!
//! Moved here out of the Junos' folder unchanged, so both render bit for bit
//! as they did.

use std::f64::consts::TAU as TWO_PI;

use crate::level::tanh_approx;

// ── BBD chorus ──
//
// Two bucket-brigade lines swept in antiphase, which is where the stereo comes
// from. What each chorus button does — how fast, how deep, round which delay,
// how much of the dry signal is kept — differs between the instruments, so
// each brings its own `ChorusTable` and the lines here are the same for all.

/// The shape the chorus clock is swept with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sweep {
    Triangle,
    Sine,
}

/// One chorus button's sweep and mix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChorusTable {
    /// The sweep rate, Hz.
    pub(crate) rate: f64,
    /// The delay the sweep is centred on, seconds.
    pub(crate) centre: f64,
    /// How far either side of the centre it swings, seconds.
    pub(crate) swing: f64,
    pub(crate) shape: Sweep,
    /// Whether the right line swings against the left.
    pub(crate) invert_r: bool,
    /// How much of the dry signal and of the delayed one reach each output.
    pub(crate) dry: f32,
    pub(crate) wet: f32,
    /// The lines' own hiss, as a peak level on the delayed signal. Zero for
    /// none, which skips it. The lines hiss while they carry sound and fall
    /// silent a line's length after it, so an idle track is silent: a DAW
    /// renders, freezes and meters on that.
    pub(crate) hiss: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct BbdChorus {
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    write_pos: usize,
    pub(crate) lfo_phase: f64,
    /// Counts samples for the hiss, so the same render hisses the same.
    hiss_seed: u64,
    /// Samples until the lines have emptied of the last sound in them.
    hiss_left: usize,
    /// How many of the most recent samples in the lines were written since
    /// they were last emptied; anything older reads as silence.
    fresh: usize,
    /// How many of the most recent samples written were silence, up to the
    /// lines' length: once it covers every fresh sample, nothing in the
    /// lines can be heard.
    quiet: usize,
}

impl BbdChorus {
    pub(crate) fn new(sr: f64) -> Self {
        let max_samples = (sr * 0.01) as usize + 2; // ~10ms max
        Self {
            delay_l: vec![0.0; max_samples],
            delay_r: vec![0.0; max_samples],
            write_pos: 0,
            lfo_phase: 0.0,
            hiss_seed: 0,
            hiss_left: 0,
            fresh: max_samples,
            quiet: max_samples,
        }
    }

    /// Whether the lines hold nothing that can be heard and will not hiss
    /// as `table` plays them: a sample of silence through them is silence,
    /// and moves nothing but the sweep and the write head.
    pub(crate) fn is_silent(&self, table: &ChorusTable) -> bool {
        self.quiet >= self.fresh && (table.hiss <= 0.0 || self.hiss_left == 0)
    }

    /// `frames` samples of silence while [`BbdChorus::is_silent`], exactly
    /// as [`BbdChorus::run`] would have run them: the sweep turns, and the
    /// write head moves on too, because where it stands is in the
    /// arithmetic of every read after it, down to the last bit.
    pub(crate) fn idle(&mut self, frames: usize, table: &ChorusTable, sr: f64) {
        for _ in 0..frames {
            self.turn(table.rate, sr);
        }
        let len = self.delay_l.len();
        // Lines emptied by `clear` still hold their old samples, hidden
        // until written over; silence is written where the head passes, as
        // `run` would have written it, so none of them comes back.
        if self.fresh < len {
            for step in 0..frames.min(len) {
                let at = (self.write_pos + step) % len;
                self.delay_l[at] = 0.0;
                self.delay_r[at] = 0.0;
            }
        }
        self.write_pos = (self.write_pos + frames) % len;
        self.fresh = self.fresh.saturating_add(frames).min(len);
        self.quiet = self.quiet.saturating_add(frames).min(len);
    }

    /// The sweep a sample on at `rate` Hz.
    #[inline]
    fn turn(&mut self, rate: f64, sr: f64) {
        self.lfo_phase += rate / sr;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
    }

    /// Empty both lines, in constant time: nothing is overwritten, but what
    /// was written before now reads as silence, exactly as a line filled
    /// with zeros would, until fresh sound has taken its place. An
    /// all-sound-off on the audio thread costs a store, not a fill.
    pub(crate) fn clear(&mut self) {
        self.fresh = 0;
        self.hiss_left = 0;
    }

    /// The table the buttons at `mode` sweep by — 0 off, then I, II and
    /// both, by the instrument's own three tables, anything past both being
    /// both — or `None` for off.
    fn table(mode: usize, modes: &[ChorusTable; 3]) -> Option<&ChorusTable> {
        mode.checked_sub(1).map(|i| &modes[i.min(2)])
    }

    /// One mono sample through the chorus with its buttons at `mode`: off
    /// is the dry signal on both sides.
    pub(crate) fn play(&mut self, input: f32, mode: usize, modes: &[ChorusTable; 3], sr: f64) -> (f32, f32) {
        match Self::table(mode, modes) {
            None => (input, input),
            Some(table) => self.run(input, table, sr),
        }
    }

    /// [`BbdChorus::is_silent`] with the buttons at `mode`. Switched off,
    /// the lines are not run, so whatever they hold waits, unchanged, for
    /// the buttons to come back on.
    pub(crate) fn is_silent_at(&self, mode: usize, modes: &[ChorusTable; 3]) -> bool {
        Self::table(mode, modes).is_none_or(|table| self.is_silent(table))
    }

    /// [`BbdChorus::idle`] with the buttons at `mode`: nothing turns while
    /// they are off.
    pub(crate) fn idle_at(&mut self, frames: usize, mode: usize, modes: &[ChorusTable; 3], sr: f64) {
        if let Some(table) = Self::table(mode, modes) {
            self.idle(frames, table, sr);
        }
    }

    /// One mono sample through the lines swept as `table` says: (left, right).
    pub(crate) fn run(&mut self, input: f32, table: &ChorusTable, sr: f64) -> (f32, f32) {
        // LFO
        self.turn(table.rate, sr);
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
        self.fresh = (self.fresh + 1).min(len);
        self.quiet = if saturated == 0.0 { (self.quiet + 1).min(len) } else { 0 };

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
        self.sample(buf, idx0) * (1.0 - frac) + self.sample(buf, idx1) * frac
    }

    /// The line at `index`, or silence where that sample was written before
    /// the line was last emptied. Its age is how far behind the write head
    /// it sits, 1 for the newest.
    #[inline]
    fn sample(&self, buf: &[f32], index: usize) -> f32 {
        let age = (self.write_pos + buf.len() - index - 1) % buf.len() + 1;
        if age <= self.fresh { buf[index] } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: ChorusTable = ChorusTable {
        rate: 0.513,
        centre: 0.0035,
        swing: 0.0018,
        shape: Sweep::Triangle,
        invert_r: true,
        dry: 0.5,
        wet: 0.5,
        hiss: 0.0,
    };

    /// Emptying the lines by forgetting what is in them sounds, to the bit,
    /// like filling them with zeros, from the next sample on.
    #[test]
    fn clearing_sounds_like_zeroed_lines() {
        let sr = 48_000.0;
        let signal = |n: usize| ((n as f32) * 0.013).sin() * 0.5;
        let mut forgot = BbdChorus::new(sr);
        for n in 0..1_000 {
            forgot.run(signal(n), &TABLE, sr);
        }
        let mut zeroed = forgot.clone();
        forgot.clear();
        zeroed.delay_l.fill(0.0);
        zeroed.delay_r.fill(0.0);
        for n in 0..2_000 {
            let input = if n % 300 < 150 { signal(n) } else { 0.0 };
            assert_eq!(forgot.run(input, &TABLE, sr), zeroed.run(input, &TABLE, sr), "sample {n}");
        }
    }

    /// A chorus idled through a silence plays on to the bit as one run
    /// through it, whether its lines emptied by themselves or were cleared
    /// with the old sound still in them, and however long the silence.
    #[test]
    fn idling_sounds_like_running_silence() {
        let sr = 48_000.0;
        let signal = |n: usize| ((n as f32) * 0.013).sin() * 0.5;
        for (cleared, silence) in [(false, 700), (true, 37), (true, 5_000)] {
            let mut ran = BbdChorus::new(sr);
            for n in 0..1_000 {
                ran.run(signal(n), &TABLE, sr);
            }
            if cleared {
                ran.clear();
            } else {
                for _ in 0..ran.delay_l.len() {
                    ran.run(0.0, &TABLE, sr);
                }
            }
            let mut idled = ran.clone();
            assert!(idled.is_silent(&TABLE));
            for _ in 0..silence {
                ran.run(0.0, &TABLE, sr);
            }
            idled.idle(silence, &TABLE, sr);
            for n in 0..2_000 {
                let (a, b) = (ran.run(signal(n), &TABLE, sr), idled.run(signal(n), &TABLE, sr));
                assert!(a.0.to_bits() == b.0.to_bits() && a.1.to_bits() == b.1.to_bits(), "sample {n}: {a:?} against {b:?}");
            }
        }
    }
}
