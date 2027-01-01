//! The reverb at rest: a tail that has died away to nothing is not run
//! while nothing comes in.
//!
//! Resting needs every memory the running algorithm touches — the
//! predelay, its input diffusion, the tank or the network and their
//! filters — at exact zero. A tail gets there about ten decay times after
//! its input stops, once each line's flush below 1e-30 has had its say: a
//! long hall takes a while, and that is right, since until then a block of
//! silence would still change it. What goes on turning meanwhile is the
//! modulator, the spring's slower clock, the coefficient glides and the
//! wet's return after a change of algorithm, and [`Reverb::rest`] moves
//! each of them on exactly as a block of silence would have.

use super::{Algorithm, Reverb, SPRING_HIGH_EVERY};

impl Reverb {
    /// Whether a block of silence would put out nothing but zeros and
    /// leave the reverb as it found it, but for what [`Reverb::rest`] moves
    /// on. Never in a geometry crossfade or while an algorithm change is
    /// waiting: those rebuild the read kernels and empty the tanks as they
    /// land, and they are over in a few tens of milliseconds.
    ///
    /// Only what the running algorithm touches is asked about. What it
    /// leaves alone — the plate's diffusers while the spring runs, say —
    /// stays just as it is whether the reverb runs or rests, and is emptied
    /// with the tanks when the algorithm changes back.
    #[must_use]
    pub fn at_rest(&self) -> bool {
        if self.fading || self.algorithm_pending.is_some() || self.bandwidth_z != 0.0 || !self.predelay.is_silent() {
            return false;
        }
        match self.algorithm {
            Algorithm::Plate => self.plate_silent() && self.diffuser.iter().all(|ap| ap.line.is_silent()),
            // The spring's three hundred sections are asked last and only
            // once the tank itself is silent: a few hundred loads, once a
            // block, against running every one of them every sample.
            Algorithm::Spring => {
                self.spring_high_hold == 0.0
                    && self.plate_silent()
                    && self.spring_low.iter().chain(&self.spring_high).all(|section| section.is_silent())
            }
            Algorithm::Room | Algorithm::Hall => {
                self.fdn_damp_z.iter().chain(&self.fdn_hp_z).all(|&z| z == 0.0)
                    && self.fdn_line.iter().all(|line| line.is_silent())
                    && self.fdn_ap.iter().all(|ap| ap.line.is_silent())
                    && self.fdn_diffuser[..self.algorithm.fdn_diffusers()].iter().all(|ap| ap.line.is_silent())
            }
        }
    }

    /// The plate's figure eight, which the spring shares: its filters, the
    /// feedback between its sides, and its lines.
    fn plate_silent(&self) -> bool {
        self.damp_z.iter().chain(&self.hp_z).chain(&self.feedback).all(|&z| z == 0.0)
            && self.tank_ap.iter().all(|ap| ap.line.is_silent())
            && self.tank_del.iter().all(|line| line.is_silent())
    }

    /// Stand in for `frames` of silence while [`Reverb::at_rest`] says so:
    /// the glides, the modulator, the wet coming back after an algorithm
    /// change, and the spring's slower clock, each moved on as `process`
    /// would have moved it, sample for sample.
    pub fn rest(&mut self, frames: usize) {
        let a = self.smooth_a;
        for smoother in [
            &mut self.decay,
            &mut self.damp_pole,
            &mut self.hp_a,
            &mut self.early,
            &mut self.diffusion,
            &mut self.width,
            &mut self.mix,
            &mut self.mod_depth,
        ] {
            smoother.settle(a, frames);
        }
        for _ in 0..frames {
            // With no crossfade running, all that is left for it to do is
            // bring the wet back after an algorithm change.
            self.advance_fades();
            self.advance_lfo();
        }
        if self.algorithm == Algorithm::Spring {
            let phase = (self.spring_phase as usize + frames) % SPRING_HIGH_EVERY as usize;
            self.spring_phase = phase as u32;
        }
    }
}
