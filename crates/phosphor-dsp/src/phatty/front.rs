//! The half of the Little Phatty that runs whether a note sounds or not:
//! the envelopes, the LFO and the noise, the mod bus, glide, both
//! oscillators and the blocker in front of the filter.
//!
//! On the instrument the oscillators never stop; the VCA closing is what
//! ends a note. So the next note finds them, and everything that moves
//! them, wherever they had got to, and a voice that rests has to move all
//! of this on exactly as if it had played. What follows the blocker — the
//! ladder, the overload's second stage, the amplifier and the output
//! coupling — is the half that resting leaves still.

use super::{
    dc_coefficient, overload_pre, LittlePhatty, Panel, Shape, MOD_FILTER_OCTAVES, MOD_PITCH_SEMITONES, OCTAVE_FEET,
};

/// What a block works out once, before its first sample: the panel, and
/// the numbers the front half reads from it at the rate.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    pub(super) panel: Panel,
    dc_coefficient: f64,
    glide_step: f64,
    mod_depth: f64,
}

/// One sample of the front half, as the filter and the amplifier take it.
pub(super) struct Front {
    /// The oscillators' mix, through the first overload stage and the
    /// blocker: the ladder's input.
    pub(super) blocked: f64,
    pub(super) filter_level: f64,
    pub(super) volume_level: f64,
    /// The mod bus's share of the cutoff, in octaves.
    pub(super) filter_mod: f64,
}

impl LittlePhatty {
    /// The block's panel, read once as every block reads it, run or rested:
    /// the envelopes retimed to it, and the front half's numbers worked out.
    pub(super) fn follow_panel(&mut self) -> Block {
        let panel = Panel::read(&self.params);
        self.filter_env.set_times(panel.f_times);
        self.volume_env.set_times(panel.v_times);
        let sr = self.sample_rate;
        Block {
            panel,
            dc_coefficient: dc_coefficient(sr),
            glide_step: panel.glide_rate / sr,
            // The manual's own example puts a vibrato at AMOUNT 50%, which a
            // linear taper would make a three-semitone one. Squaring the knob
            // spends its first half on the depths a player reaches for.
            mod_depth: panel.mod_amount * panel.mod_amount * self.mod_wheel,
        }
    }

    /// One sample of the front half.
    #[inline]
    pub(super) fn front(&mut self, block: &Block) -> Front {
        let panel = &block.panel;
        let sr = self.sample_rate;

        // ── Control rate, which on a monosynth is the sample rate ──

        let filter_level = self.filter_env.tick();
        let volume_level = self.volume_env.tick();

        let (lfo_value, lfo_wrapped) = self.lfo.tick(panel.lfo_hz, sr, panel.mod_src.min(3));
        let noise = self.noise.tick();
        if lfo_wrapped {
            self.sample_hold = noise;
        }

        let source = match panel.mod_src {
            4 => {
                if panel.src5 == 0 {
                    filter_level
                } else {
                    self.sample_hold
                }
            }
            5 => {
                if panel.src6 == 0 {
                    self.osc2_previous
                } else {
                    noise
                }
            }
            _ => lfo_value,
        };
        let modulation = source * block.mod_depth;

        // One amount, up to two destinations: "The Modulation AMOUNT
        // control specifies both the primary and secondary modulation
        // amounts - there is no separate amount control for the secondary
        // modulation" (page 36).
        let mut pitch_mod = 0.0;
        let mut filter_mod = 0.0;
        let mut wave_mod = 0.0;
        let mut osc2_mod = 0.0;
        let destinations = [Some(panel.mod_dest), panel.mod_dest2.checked_sub(1)];
        for destination in destinations.into_iter().flatten() {
            match destination {
                1 => filter_mod += modulation * MOD_FILTER_OCTAVES,
                2 => wave_mod += modulation,
                3 => osc2_mod += modulation * MOD_PITCH_SEMITONES,
                _ => pitch_mod += modulation * MOD_PITCH_SEMITONES,
            }
        }

        // Glide, at a constant rate in semitones per second.
        if panel.glide_on {
            let remaining = self.target_note - self.glide_note;
            if remaining.abs() <= block.glide_step {
                self.glide_note = self.target_note;
            } else {
                self.glide_note += block.glide_step.copysign(remaining);
            }
        } else {
            self.glide_note = self.target_note;
        }

        // ── Oscillators ──

        let bend = self.bend * if self.bend >= 0.0 { panel.bend_up } else { -panel.bend_down };
        let base = self.glide_note + panel.fine + panel.octave + bend + pitch_mod;
        let octaves1 = (base - 69.0) / 12.0;
        let octaves2 = (base - 69.0 + panel.o2_detune + osc2_mod) / 12.0;
        let hz1 = 440.0 * self.pitch[0].get(octaves1.to_bits(), || octaves1.exp2()) * OCTAVE_FEET[panel.o1_oct];
        let hz2 = 440.0 * self.pitch[1].get(octaves2.to_bits(), || octaves2.exp2()) * OCTAVE_FEET[panel.o2_oct];
        let dt1 = (hz1 / sr).clamp(0.0, 0.45);
        let dt2 = (hz2 / sr).clamp(0.0, 0.45);

        // "Although the waveforms can be set from the front panel
        // individually for each oscillator, modulation is applied to both
        // waveform controls simultaneously" (page 12).
        let shape1 = Shape::at(panel.o1_wave + wave_mod);
        let shape2 = Shape::at(panel.o2_wave + wave_mod);

        // Where in this sample oscillator 1 restarts, which is the only
        // thing oscillator 2 needs from it. Read before the tick, because
        // the tick is what moves the phase past it.
        let sync_at = if panel.sync && dt1 > 0.0 && self.osc1.phase + dt1 >= 1.0 {
            Some((1.0 - self.osc1.phase) / dt1)
        } else {
            None
        };

        let out1 = self.osc1.tick(dt1, &shape1, None);
        let out2 = self.osc2.tick(dt2, &shape2, sync_at);
        self.osc2_previous = out2;
        let mix = out1 * panel.o1_level + out2 * panel.o2_level;

        let driven = overload_pre(mix, panel.overload);
        let blocked = self.dc.tick(driven, block.dc_coefficient);

        Front { blocked, filter_level, volume_level, filter_mod }
    }

    /// No key down, the amplifier closed and the output coupling empty:
    /// with the VCA shut the back half puts out exact zeros whatever it is
    /// fed. The ladder is left as it is while resting, and that is safe
    /// because nothing hears it: the next note is a fresh one into a
    /// closed amplifier, which starts the ladder over from the resonance
    /// alone (see `note_on`), and until then everything it passes is
    /// multiplied by the closed VCA.
    pub(super) fn resting(&self) -> bool {
        self.held_len == 0 && !self.volume_env.is_active() && self.coupling.is_silent()
    }

    /// `frames` samples of the front half, exactly as `process` runs them.
    pub(super) fn rest_front(&mut self, frames: usize) {
        let block = self.follow_panel();
        for _ in 0..frames {
            self.front(&block);
        }
    }
}
