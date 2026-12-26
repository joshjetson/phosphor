//! The Leslie's motors: how fast each rotor turns, and how it gets there.
//!
//! A 122 has a fast motor and a slow (chorale) motor for each rotor; the
//! switch changes which one drives it, and a rotor's own inertia sets how
//! long it takes to arrive — the light horn in about a second, the heavy
//! drum in several. Stop brakes both (V: the Leslie 122 manual's brake
//! accessory).
//!
//! Speeds measured on a 147, middle pulley (V: the Leslie FAQ, quoted on
//! HammondWiki's LeslieRotationSpeed): horn 400 rpm fast and 48 slow; drum
//! 342 and 40. The horn is always the faster.
//!
//! How quickly each arrives is an estimate (E): a one-pole approach with
//! time constants of 0.7 s up and 0.9 s down for the horn, 4.0 s up and
//! 1.4 s down for the drum — players report "about a second" for the horn,
//! longer than setBfree's published 0.16/0.32 s; the drum's are setBfree's.
//! The RAMP knob scales all four.

/// The three positions of the speed switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speed {
    Stop,
    Slow,
    Fast,
}

impl Speed {
    /// From the switch's position, 0-2.
    pub(crate) fn from_position(position: usize) -> Self {
        match position {
            0 => Self::Stop,
            1 => Self::Slow,
            _ => Self::Fast,
        }
    }
}

/// One rotor's motors and inertia.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Motor {
    /// Turns a second now.
    hz: f64,
    slow_hz: f64,
    fast_hz: f64,
    /// Time constants, in seconds, speeding up and slowing down.
    up: f64,
    down: f64,
}

impl Motor {
    pub(crate) const HORN: Self = Self::new(48.0, 400.0, 0.7, 0.9);
    pub(crate) const DRUM: Self = Self::new(40.0, 342.0, 4.0, 1.4);

    const fn new(slow_rpm: f64, fast_rpm: f64, up: f64, down: f64) -> Self {
        Self { hz: slow_rpm / 60.0, slow_hz: slow_rpm / 60.0, fast_hz: fast_rpm / 60.0, up, down }
    }

    /// The speed `speed` drives this rotor at, in turns a second.
    #[must_use]
    pub(crate) fn target(&self, speed: Speed) -> f64 {
        match speed {
            Speed::Stop => 0.0,
            Speed::Slow => self.slow_hz,
            Speed::Fast => self.fast_hz,
        }
    }

    /// Run toward `speed` for `seconds` with the time constants times
    /// `ramp`, answering the speeds at the start and the end: the rotor's
    /// speed moves on a straight line between them across the block. One
    /// `exp` a block.
    pub(crate) fn run(&mut self, speed: Speed, seconds: f64, ramp: f64) -> (f64, f64) {
        let start = self.hz;
        let target = self.target(speed);
        let tau = if target > start { self.up } else { self.down } * ramp;
        self.hz = target + (start - target) * (-seconds / tau).exp();
        (start, self.hz)
    }

    /// At `speed` already: a render from the top starts with the rotors
    /// turning as they were set, not spinning up.
    pub(crate) fn settle(&mut self, speed: Speed) {
        self.hz = self.target(speed);
    }
}
