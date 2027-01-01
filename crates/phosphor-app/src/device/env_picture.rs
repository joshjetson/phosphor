//! Where an envelope's picture puts things: its stages along the time
//! axis, and where a note that is sounding is along it now.
//!
//! The picture draws the envelope to time scale with a stretch of held key
//! in the middle, so the sustain — a level, not a time — has somewhere to
//! be. The terminal's braille drawing, a window's smooth one and the
//! moving dot all place by this one layout, so the dot is always on the
//! line it rides.

use phosphor_dsp::synth::EnvShape;

/// The stages, in the order they run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
}

impl Stage {
    pub const ALL: [Self; 4] = [Self::Attack, Self::Decay, Self::Sustain, Self::Release];
}

/// How much of the drawing's height the peak reaches: headroom, so the
/// top of the attack is not the frame.
pub const PEAK: f64 = 0.92;

/// An envelope laid out across a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvLayout {
    pub shape: EnvShape,
    /// When the drawn key is let go, in seconds.
    pub gate: f64,
    /// The whole drawing, in seconds.
    pub total: f64,
    /// Where each stage starts and the last ends, as fractions across:
    /// attack (a delay and a hold inside it), decay, sustain, release.
    pub bounds: [f64; 5],
}

impl EnvLayout {
    #[must_use]
    pub fn of(shape: &EnvShape) -> Self {
        // The held stretch a quarter of the timed ones, and never nothing.
        let sustained = (shape.timed() * 0.25).max(0.05);
        let gate = shape.held_for() + sustained;
        let total = gate + shape.release;
        let bounds = [0.0, shape.delay + shape.attack + shape.hold, shape.held_for(), gate, total].map(|t| t / total);
        Self { shape: *shape, gate, total, bounds }
    }

    /// The drawn height at `x` across, 0..1 up.
    #[must_use]
    pub fn height(&self, x: f64) -> f64 {
        self.shape.level(self.gate, x * self.total) * PEAK
    }

    /// The stage `x` across falls in.
    #[must_use]
    pub fn stage_at(&self, x: f64) -> Stage {
        let i = (1..4).take_while(|&i| x >= self.bounds[i]).count();
        Stage::ALL[i]
    }

    /// Where a note is along the drawing: `since` seconds after its key went
    /// down, let go after `held` seconds if it has been. A key still down
    /// past the decay waits on the sustain, halfway along its stretch; a key
    /// let go rides the release from the gate; a key let go early jumps to
    /// the release as the voice does. `None` once the release is over.
    #[must_use]
    pub fn place(&self, since: f64, held: Option<f64>) -> Option<f64> {
        let s = &self.shape;
        let x = match held {
            Some(held) if since >= held => {
                let after = since - held;
                if after >= s.release {
                    return None;
                }
                self.gate + after
            }
            _ if since < s.held_for() => since.max(0.0),
            _ => (s.held_for() + self.gate) / 2.0,
        };
        Some((x / self.total).clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> EnvLayout {
        EnvLayout::of(&EnvShape::new(0.1, 0.2, 0.5, 0.4))
    }

    /// The stages sit end to end across the whole drawing, each as long as
    /// its time, the sustain's stretch a quarter of the timed ones.
    #[test]
    fn the_stages_are_laid_end_to_end_to_time_scale() {
        let l = layout();
        let sustained = 0.7 * 0.25;
        assert!((l.gate - (0.3 + sustained)).abs() < 1e-12);
        assert!((l.total - (0.7 + sustained)).abs() < 1e-12);
        assert_eq!(l.bounds[0], 0.0);
        assert!((l.bounds[4] - 1.0).abs() < 1e-12);
        assert!((l.bounds[1] - 0.1 / l.total).abs() < 1e-12);
        assert!(l.bounds.windows(2).all(|w| w[0] <= w[1]));
        // The height is the envelope's own level, under the headroom.
        assert!((l.height(l.bounds[1]) - PEAK).abs() < 1e-9, "the attack's top is the peak");
        assert!((l.height((l.bounds[2] + l.bounds[3]) / 2.0) - 0.5 * PEAK).abs() < 1e-9, "the sustain is its level");
        assert_eq!(l.height(1.0), 0.0);
    }

    /// A held note runs the attack and decay, then waits on the sustain; let
    /// go it rides the release and is gone at its end; let go in the attack
    /// it jumps to the release.
    #[test]
    fn a_note_is_placed_in_the_stage_it_is_in() {
        let l = layout();
        let at = |since, held| l.place(since, held).map(|x| l.stage_at(x));
        assert_eq!(at(0.05, None), Some(Stage::Attack));
        assert_eq!(at(0.2, None), Some(Stage::Decay));
        assert_eq!(at(5.0, None), Some(Stage::Sustain));
        assert_eq!(at(5.0, Some(4.9)), Some(Stage::Release));
        assert_eq!(at(5.0, Some(4.0)), None, "the release is over");
        assert_eq!(at(0.06, Some(0.05)), Some(Stage::Release), "let go early, the release");
        let waiting = l.place(9.0, None).unwrap();
        assert!(waiting > l.bounds[2] && waiting < l.bounds[3]);
    }
}
