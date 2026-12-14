//! An encoder's two pins, A and B, as clicks.
//!
//! Turning the shaft walks the pins through a two-bit Gray code, four steps
//! to a full cycle. The deck's encoder, an Alps EC11E15244G1, has 30 detents
//! and 15 pulses a turn: each click is half a cycle, two steps, and the shaft
//! comes to rest with A and B equal — both open or both closed. So a click is
//! counted every [`STEPS_PER_CLICK`] steps. (An encoder with as many detents
//! as pulses clicks once per full cycle and would need this set to 4.) A step
//! that skips a state is contact bounce and counts for nothing. Clicks are
//! counted from the rest position the encoder started in, so the count lands
//! as the shaft drops into each detent.
//!
//! Which way counts as clockwise depends on which pin is wired to A; the
//! deck flips every encoder at once if the board is built the other way.

/// Gray-code steps in one detent of the deck's encoder.
pub const STEPS_PER_CLICK: i8 = 2;

/// The step each (previous, current) pair of states makes: +1, -1 or 0.
const STEPS: [i8; 16] = [0, -1, 1, 0, 1, 0, 0, -1, -1, 0, 0, 1, 0, 1, -1, 0];

#[derive(Debug, Clone, Copy, Default)]
pub struct Quadrature {
    state: u8,
    steps: i8,
}

impl Quadrature {
    pub const fn new(a: bool, b: bool) -> Self {
        Self { state: ((a as u8) << 1) | b as u8, steps: 0 }
    }

    /// One reading of the pins. Returns whole clicks completed, positive
    /// clockwise.
    pub fn update(&mut self, a: bool, b: bool) -> i8 {
        let now = ((a as u8) << 1) | b as u8;
        self.steps += STEPS[usize::from((self.state << 2) | now)];
        self.state = now;
        let clicks = self.steps / STEPS_PER_CLICK;
        self.steps -= clicks * STEPS_PER_CLICK;
        clicks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One full cycle the table counts as clockwise: 11 → 01 → 00 → 10 → 11.
    const CW: [(bool, bool); 4] = [(false, true), (false, false), (true, false), (true, true)];

    /// A full cycle is two detents on a 30-detent, 15-pulse encoder: one click
    /// as the shaft drops into 00, the second back at 11.
    #[test]
    fn a_full_cycle_is_two_clicks_either_way() {
        let mut q = Quadrature::new(true, true);
        let clicks = CW.map(|(a, b)| q.update(a, b));
        assert_eq!(clicks, [0, 1, 0, 1], "a click at each rest, 00 and 11");
        let mut total = 2;
        for (a, b) in CW.iter().rev().skip(1).chain([(true, true)].iter()) {
            total += q.update(*a, *b);
        }
        assert_eq!(total, 0, "the same cycle backwards is two clicks back");
    }

    /// Stopping halfway between detents and going back counts nothing.
    #[test]
    fn half_a_detent_and_back_is_nothing() {
        let mut q = Quadrature::new(true, true);
        assert_eq!(q.update(false, true), 0);
        assert_eq!(q.update(true, true), 0);
        assert_eq!(q.update(false, true), 0);
        assert_eq!(q.update(false, false), 1);
    }

    #[test]
    fn bounce_at_rest_adds_nothing() {
        let mut q = Quadrature::new(true, true);
        let mut total = 0;
        for _ in 0..10 {
            total += q.update(true, false);
            total += q.update(true, true);
        }
        assert_eq!(total, 0);
    }
}
