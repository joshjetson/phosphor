//! The delay at rest: once its repeats have died away to nothing, a delay
//! with nothing coming in is not run.
//!
//! Resting needs both lines wholly silent — each counts the zeros written
//! to it, so that is known without reading five seconds of line — and
//! every filter, detector and follower the loop runs through at exact
//! zero. What goes on moving meanwhile is the glides, the read heads
//! walking or crossing to a new time, and the modulation (the bucket
//! brigade's wandering clock, the tape's wow, flutter and scrape), and
//! [`Delay::rest`] moves each of them on exactly as a block of silence
//! would have. A loop that never decays — frozen with something in it, or
//! fed back hard enough to sing — never rests, as it should not.

use super::{heads_reading, is_frozen, mode_of, Delay, DcBlock, Head, LoopFilter, Mode, TimeMode, BBD_WANDER_HZ};

impl Delay {
    /// Whether a block of silence would put out nothing but zeros and
    /// leave the delay as it found it, but for what [`Delay::rest`] moves
    /// on.
    ///
    /// Asked before the block's controls are settled, so what the loop
    /// runs through is read from the controls themselves. Only what the
    /// block would touch is asked about: a head the current mode does not
    /// read, or a follower another mode uses, keeps whatever it holds
    /// whether the delay runs or rests.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        if self.duck_env != 0.0 || !self.line.iter().all(|line| line.is_silent()) {
            return false;
        }
        if is_frozen(&self.params) {
            // Frozen, the loop is the lines alone, and they are silent.
            return true;
        }
        let mode = mode_of(&self.params);
        let heads = heads_reading(mode, &self.params);
        let quiet = |channel: usize| {
            self.dc[channel].is_silent()
                && (mode != Mode::Bbd || self.compander[channel] == 0.0)
                && self.filters[channel].iter().zip(heads).all(|(filter, on)| !on || filter.is_silent(mode))
        };
        quiet(0) && quiet(1)
    }

    /// Stand in for a block of `frames` of silence at `tempo_bpm` while
    /// [`Delay::at_rest`] says so: the block's controls settled as
    /// `process` settles them, then the glides, the read heads and the
    /// modulation moved on sample for sample.
    pub fn rest(&mut self, frames: usize, tempo_bpm: f64) {
        self.resolve(tempo_bpm);
        let a = self.smooth_a;
        for smoother in [&mut self.mix, &mut self.width, &mut self.feedback, &mut self.duck] {
            smoother.settle(a, frames);
        }
        let repitching = self.resolved_time_mode == TimeMode::Repitch;
        for head in &mut self.head {
            head.rest(repitching, frames);
        }
        match self.mode {
            Mode::Digital => {}
            Mode::Bbd => {
                for _ in 0..frames {
                    self.wander.tick(BBD_WANDER_HZ, self.sample_rate);
                }
            }
            Mode::Tape => {
                for _ in 0..frames {
                    self.turn_tape();
                }
            }
        }
    }
}

impl Head {
    /// [`Head::advance`] `frames` times over, stopping once it has nothing
    /// left to do: a crossfade landed, or a walk so near its length that a
    /// step moves it nowhere — from there every step would be the same.
    fn rest(&mut self, repitching: bool, frames: usize) {
        for _ in 0..frames {
            if !repitching && !self.fading {
                return;
            }
            let before = self.now.to_bits();
            self.advance(repitching);
            if repitching && self.now.to_bits() == before {
                return;
            }
        }
    }
}

impl LoopFilter {
    /// Whether the memories `mode` runs through are empty: the two poles,
    /// and the head bump on tape.
    fn is_silent(&self, mode: Mode) -> bool {
        self.lp == 0.0 && self.hp == 0.0 && (mode != Mode::Tape || (self.bump.z1 == 0.0 && self.bump.z2 == 0.0))
    }
}

impl DcBlock {
    fn is_silent(&self) -> bool {
        self.x1 == 0.0 && self.y1 == 0.0
    }
}
