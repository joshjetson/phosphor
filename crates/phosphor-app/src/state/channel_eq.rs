//! The channel EQ's knobs as the player turns them: their steps, their
//! centres, the words they read and where their dials point.
//!
//! The sound is [`phosphor_dsp::fx::channel_eq`]'s; this is the hand on
//! it. One place, so the mixer's keys, its mouse, a learned knob and the
//! drawing can never disagree about what a step of HIGH is.

use phosphor_dsp::fx::channel_eq::{EqSettings, GAIN_RANGE_DB, MID_DEFAULT_HZ, MID_MAX_HZ, MID_MIN_HZ};

/// One of the EQ's four turning controls, top to bottom as a console
/// stacks them: treble on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EqKnob {
    High,
    Mid,
    /// The mid's frequency.
    Freq,
    Low,
}

impl EqKnob {
    pub const ALL: [Self; 4] = [Self::High, Self::Mid, Self::Freq, Self::Low];

    /// A gain's press: half a decibel, fine enough to set and coarse
    /// enough that ±15 is sixty presses.
    pub const GAIN_STEP_DB: f32 = 0.5;

    /// How many presses `H`/`L` (or a coarse drag) is: three decibels of
    /// gain, an octave of the mid.
    pub const STRIDE: i32 = 6;

    /// A press of the mid's frequency, in octaves: a sixth, the steps a
    /// console's sweep pot is marked in.
    pub const FREQ_STEP_OCTAVES: f32 = 1.0 / 6.0;

    /// Its name on the strip.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "HIGH",
            Self::Mid => "MID",
            Self::Freq => "FREQ",
            Self::Low => "LOW",
        }
    }

    /// Its initial on a narrow strip.
    #[must_use]
    pub fn initial(self) -> char {
        match self {
            Self::High => 'H',
            Self::Mid => 'M',
            Self::Freq => 'f',
            Self::Low => 'L',
        }
    }

    /// Whether it turns either way from a centre: the gains do.
    #[must_use]
    pub fn bipolar(self) -> bool {
        self != Self::Freq
    }

    /// `steps` presses of it on `eq`, kept inside its travel.
    pub fn step(self, eq: &mut EqSettings, steps: i32) {
        let gain = |db: &mut f32| *db = (*db + steps as f32 * Self::GAIN_STEP_DB).clamp(-GAIN_RANGE_DB, GAIN_RANGE_DB);
        match self {
            Self::High => gain(&mut eq.high_db),
            Self::Mid => gain(&mut eq.mid_db),
            Self::Low => gain(&mut eq.low_db),
            // On a grid of sixths of an octave through 1 kHz, so stepping
            // up and back down lands where it started, never an ulp away.
            Self::Freq => {
                let n = Self::freq_index(eq.mid_hz) + steps;
                let hz = MID_DEFAULT_HZ * 2f32.powf(n as f32 * Self::FREQ_STEP_OCTAVES);
                eq.mid_hz = hz.clamp(MID_MIN_HZ, MID_MAX_HZ);
            }
        }
    }

    /// Back to its centre: 0 dB, or the mid at 1 kHz.
    pub fn reset(self, eq: &mut EqSettings) {
        match self {
            Self::High => eq.high_db = 0.0,
            Self::Mid => eq.mid_db = 0.0,
            Self::Low => eq.low_db = 0.0,
            Self::Freq => eq.mid_hz = MID_DEFAULT_HZ,
        }
    }

    /// What it is set to, in its own unit: dB, or Hz.
    #[must_use]
    pub fn value(self, eq: &EqSettings) -> f32 {
        match self {
            Self::High => eq.high_db,
            Self::Mid => eq.mid_db,
            Self::Low => eq.low_db,
            Self::Freq => eq.mid_hz,
        }
    }

    /// Where its dial points, 0..1: the gains with 0 dB at the middle, the
    /// frequency along its sweep by octaves.
    #[must_use]
    pub fn fraction(self, eq: &EqSettings) -> f32 {
        match self {
            Self::Freq => (eq.mid_hz / MID_MIN_HZ).log2() / (MID_MAX_HZ / MID_MIN_HZ).log2(),
            gain => (gain.value(eq) + GAIN_RANGE_DB) / (2.0 * GAIN_RANGE_DB),
        }
        .clamp(0.0, 1.0)
    }

    /// What it reads, in four columns or fewer: `+2.5`, `-12`, `0`, `1.2k`.
    #[must_use]
    pub fn words(self, eq: &EqSettings) -> String {
        match self {
            Self::Freq => freq_words(eq.mid_hz),
            gain => gain_words(gain.value(eq)),
        }
    }

    /// What the bar says when it is turned: `HIGH +2.5 dB`, `MID at 1.2k`.
    #[must_use]
    pub fn status(self, eq: &EqSettings) -> String {
        match self {
            Self::Freq => format!("MID at {} Hz", freq_words(eq.mid_hz)),
            gain => format!("{} {} dB", gain.label(), gain_words(gain.value(eq))),
        }
    }

    /// How many presses its whole travel is, ends included: what a learned
    /// knob's 128 positions are spread over.
    #[must_use]
    pub fn rungs(self) -> usize {
        match self {
            Self::Freq => (Self::freq_index(MID_MAX_HZ) - Self::freq_index(MID_MIN_HZ) + 1) as usize,
            _ => (2.0 * GAIN_RANGE_DB / Self::GAIN_STEP_DB) as usize + 1,
        }
    }

    /// Which of [`EqKnob::rungs`] it stands on, 0 at the bottom.
    #[must_use]
    pub fn rung(self, eq: &EqSettings) -> i32 {
        match self {
            Self::Freq => Self::freq_index(eq.mid_hz) - Self::freq_index(MID_MIN_HZ),
            gain => ((gain.value(eq) + GAIN_RANGE_DB) / Self::GAIN_STEP_DB).round() as i32,
        }
    }

    /// The sixth of an octave from 1 kHz a frequency is nearest, kept
    /// inside the sweep.
    fn freq_index(hz: f32) -> i32 {
        let n = ((hz / MID_DEFAULT_HZ).log2() / Self::FREQ_STEP_OCTAVES).round() as i32;
        let low = ((MID_MIN_HZ / MID_DEFAULT_HZ).log2() / Self::FREQ_STEP_OCTAVES).ceil() as i32;
        let high = ((MID_MAX_HZ / MID_DEFAULT_HZ).log2() / Self::FREQ_STEP_OCTAVES).floor() as i32;
        n.clamp(low, high)
    }

    /// Whether it is away from its centre.
    #[must_use]
    pub fn is_moved(self, eq: &EqSettings) -> bool {
        match self {
            Self::Freq => eq.mid_hz != MID_DEFAULT_HZ,
            gain => gain.value(eq) != 0.0,
        }
    }
}

/// A gain in four columns at most: one decimal under ten, whole above, and
/// the centre a plain `0`.
#[must_use]
pub fn gain_words(db: f32) -> String {
    if db == 0.0 {
        "0".into()
    } else if db.abs() < 10.0 {
        format!("{db:+.1}")
    } else {
        format!("{db:+.0}")
    }
}

/// A frequency as a console's pot is marked: `250`, `1.2k`, `8k`.
#[must_use]
pub fn freq_words(hz: f32) -> String {
    if hz < 1_000.0 {
        format!("{hz:.0}")
    } else if hz < 9_950.0 && ((hz / 100.0).round() % 10.0) != 0.0 {
        format!("{:.1}k", hz / 1_000.0)
    } else {
        format!("{:.0}k", hz / 1_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gains step in halves of a decibel and stop at their ends; the
    /// mid sweeps in sixths of an octave, an octave a stride, and comes back
    /// to where it started.
    #[test]
    fn the_knobs_step_and_stop() {
        let mut eq = EqSettings::FLAT;
        EqKnob::High.step(&mut eq, 3);
        assert_eq!(eq.high_db, 1.5);
        EqKnob::High.step(&mut eq, 1_000);
        assert_eq!(eq.high_db, GAIN_RANGE_DB);
        EqKnob::Low.step(&mut eq, -EqKnob::STRIDE);
        assert_eq!(eq.low_db, -3.0);
        EqKnob::Freq.step(&mut eq, EqKnob::STRIDE);
        assert!((eq.mid_hz - 2_000.0).abs() < 1.0, "{}", eq.mid_hz);
        EqKnob::Freq.step(&mut eq, -EqKnob::STRIDE);
        assert_eq!(eq.mid_hz, 1_000.0, "the sweep did not come back");
        EqKnob::Freq.step(&mut eq, -1_000);
        assert_eq!(eq.mid_hz, MID_MIN_HZ);
        for knob in EqKnob::ALL {
            knob.reset(&mut eq);
            assert!(!knob.is_moved(&eq));
        }
        assert_eq!(eq, EqSettings::FLAT);
    }

    /// The dials: a gain's centre is the middle, the sweep's ends are the
    /// ends.
    #[test]
    fn the_dials_point_where_the_values_are() {
        let eq = EqSettings { mid_hz: MID_MAX_HZ, low_db: -GAIN_RANGE_DB, ..EqSettings::FLAT };
        assert_eq!(EqKnob::High.fraction(&eq), 0.5);
        assert_eq!(EqKnob::Low.fraction(&eq), 0.0);
        assert_eq!(EqKnob::Freq.fraction(&eq), 1.0);
    }

    /// The words fit four columns and read as a console's markings.
    #[test]
    fn the_words_are_short() {
        assert_eq!(gain_words(0.0), "0");
        assert_eq!(gain_words(2.5), "+2.5");
        assert_eq!(gain_words(-12.0), "-12");
        assert_eq!(freq_words(250.0), "250");
        assert_eq!(freq_words(1_000.0), "1k");
        assert_eq!(freq_words(1_260.0), "1.3k");
        assert_eq!(freq_words(8_000.0), "8k");
        for db in [-15.0, -9.5, 0.5, 15.0] {
            assert!(gain_words(db).chars().count() <= 4, "{db}");
        }
    }
}
