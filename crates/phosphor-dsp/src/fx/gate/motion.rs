//! How the gate's gain moves between open and shut, without a click.
//!
//! A gain that rises does so in a straight line of amplitude, taking
//! exactly the time set: a transient's front comes through whole, the way
//! a fader pushed up quickly lets it. A gain that falls does so in a
//! straight line of decibels, taking exactly the time set to cover the
//! range: the exponential fade a ringing sound makes on its own, so a
//! closing gate sounds like a note ending rather than being cut. A gate
//! fully shut falls to −80 dB and is then exact zero, a step of a
//! ten-thousandth that nothing hears.
//!
//! Which time a move takes is which event made it: the key arriving moves
//! the gain at the attack — up for a gate, down for a ducker — and the key
//! leaving moves it back at the release.

/// A gain below this is exact zero when the gate shuts all the way.
const SILENCE: f64 = 1.0e-4;

/// How each kind of move goes, worked once a block.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rates {
    /// The step a rise takes a sample, and the factor a fall takes, for a
    /// move the key's arrival made…
    pub(super) arrive_rise: f64,
    pub(super) arrive_fall: f64,
    /// …and for one its leaving made.
    pub(super) leave_rise: f64,
    pub(super) leave_fall: f64,
}

impl Rates {
    /// For an attack and a release of so many samples, a gain that moves
    /// between one and `floor`, over `span_db` decibels.
    pub(super) fn new(attack: f64, release: f64, floor: f64, span_db: f64) -> Self {
        let rise = |samples: f64| (1.0 - floor) / samples.max(1.0);
        let fall = |samples: f64| 10f64.powf(-span_db / (20.0 * samples.max(1.0)));
        Self { arrive_rise: rise(attack), arrive_fall: fall(attack), leave_rise: rise(release), leave_fall: fall(release) }
    }
}

/// The gain, where it is.
#[derive(Debug, Clone, Copy)]
pub(super) struct Motion {
    gain: f64,
}

impl Motion {
    /// At rest shut (a gate's) or open (a ducker's).
    pub(super) fn new(gain: f64) -> Self {
        Self { gain }
    }

    pub(super) fn set(&mut self, gain: f64) {
        self.gain = gain;
    }

    /// Where the gain is.
    pub(super) fn gain(&self) -> f64 {
        self.gain
    }

    /// One sample towards `target` (one or the floor), the key `arrived`
    /// or not. A floor turned up past the gain lifts it at the rise's own
    /// pace, so the range is a knob a lane can move.
    #[inline]
    pub(super) fn tick(&mut self, target: f64, arrived: bool, r: &Rates) -> f64 {
        if self.gain < target {
            let step = if arrived { r.arrive_rise } else { r.leave_rise };
            self.gain = (self.gain + step).min(target);
        } else if self.gain > target {
            let factor = if arrived { r.arrive_fall } else { r.leave_fall };
            self.gain = (self.gain * factor).max(target);
            if target == 0.0 && self.gain < SILENCE {
                self.gain = 0.0;
            }
        }
        self.gain
    }
}
