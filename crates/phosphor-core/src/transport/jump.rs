//! The playhead's queued jump: `'` and a digit asks for a section, and the
//! song goes there on the next bar line rather than mid-phrase — the way
//! Ableton's locators and Bitwig's cue markers fire on the launch quantise.
//!
//! The front end works out both ticks; the audio thread only has to notice
//! the playhead crossing the first and put it on the second, which it does
//! inside the advance, as it does a loop's wrap. Two atomics hold the pair.
//! The writer clears the first before it writes the second, and fires on a
//! compare-and-swap of the first, so a jump replaced while the audio thread
//! is looking at it either fires as the new one or not at all — never as
//! half of each.

use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};

use super::Transport;

/// No jump waiting, or none landed.
pub(super) const NONE: i64 = i64::MIN;

impl Transport {
    /// Go to `to` when the playhead reaches `at`. Replaces any jump
    /// already waiting.
    pub fn queue_jump(&self, at: i64, to: i64) {
        self.jump_at.store(NONE, Release);
        self.jump_to.store(to, Release);
        self.jump_at.store(at, Release);
    }

    /// Forget the jump waiting, if there is one.
    pub fn cancel_jump(&self) {
        self.jump_at.store(NONE, Release);
    }

    /// The jump waiting: where, and where to.
    #[must_use]
    pub fn pending_jump(&self) -> Option<(i64, i64)> {
        let at = self.jump_at.load(Acquire);
        (at != NONE).then(|| (at, self.jump_to.load(Acquire)))
    }

    /// Where the last jump landed, once: the mixer starts the next block's
    /// window there, so the notes on the downbeat it landed on play.
    pub fn take_landing(&self) -> Option<i64> {
        let landed = self.jump_landed.swap(NONE, AcqRel);
        (landed != NONE).then_some(landed)
    }

    /// A playhead moving from `from` to `to` this block, after the waiting
    /// jump: if the block crosses its bar line, the part of the block past
    /// the line is carried on from the jump's target instead.
    pub(super) fn take_jump(&self, from: i64, to: i64) -> i64 {
        let at = self.jump_at.load(Acquire);
        if at == NONE || !(from < at && at <= to) {
            return to;
        }
        let target = self.jump_to.load(Acquire);
        if self.jump_at.compare_exchange(at, NONE, AcqRel, Acquire).is_err() {
            return to;
        }
        self.jump_landed.store(target, Release);
        target + (to - at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempo_map::TempoMap;

    const BAR: i64 = Transport::PPQ * 4;

    /// A jump waits for its bar line, lands on its target carrying the
    /// block's overshoot, and fires once.
    #[test]
    fn a_jump_fires_at_its_bar_line_and_only_once() {
        let t = Transport::new(120.0);
        t.play();
        t.set_position(BAR - 100);
        t.queue_jump(BAR, 8 * BAR);
        assert_eq!(t.pending_jump(), Some((BAR, 8 * BAR)));
        assert_eq!(t.take_jump(BAR - 100, BAR - 10), BAR - 10, "fired before its bar line");
        assert_eq!(t.take_jump(BAR - 10, BAR + 30), 8 * BAR + 30);
        assert_eq!(t.take_landing(), Some(8 * BAR));
        assert_eq!(t.take_landing(), None, "a landing is read once");
        assert_eq!(t.pending_jump(), None);
        assert_eq!(t.take_jump(BAR - 10, BAR + 30), BAR + 30, "fired twice");
    }

    /// Through the real advance: the playhead goes from the end of bar 1
    /// to bar 9.
    #[test]
    fn the_advance_takes_the_jump() {
        let t = Transport::new(120.0);
        t.play();
        t.set_position(BAR - 10);
        t.queue_jump(BAR, 8 * BAR);
        // 120 bpm at 48 kHz: 960 ticks a half-second, so 480 frames is 19.2
        // ticks — across the bar line.
        t.advance(480, 48_000);
        assert_eq!(t.position_ticks(), 8 * BAR + 9);
    }

    /// Stop forgets the jump; so does a cancel.
    #[test]
    fn stop_and_cancel_forget_the_jump() {
        let t = Transport::new(120.0);
        t.queue_jump(BAR, 0);
        t.cancel_jump();
        assert_eq!(t.pending_jump(), None);
        t.queue_jump(BAR, 0);
        t.stop();
        assert_eq!(t.pending_jump(), None);
    }

    /// With the loop on, a jump queued at the loop's end fires there
    /// instead of the loop going round first — on one tempo and through a
    /// map of several alike.
    #[test]
    fn a_jump_at_the_loop_end_wins_over_the_wrap() {
        let changing = TempoMap::new(
            vec![
                crate::tempo_map::TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                crate::tempo_map::TempoPoint { tick: 16 * BAR, centibpm: 9_000, ramp: false },
            ],
            Vec::new(),
        );
        for map in [TempoMap::constant(12_000), changing] {
            let t = Transport::new(120.0);
            t.set_loop_range(0, 2 * BAR);
            t.toggle_loop();
            t.play();
            t.set_position(2 * BAR - 10);
            t.queue_jump(2 * BAR, BAR);
            t.advance_on(480, 48_000, &map);
            assert_eq!(t.position_ticks(), BAR + 9, "the loop went round before the jump");
        }
    }

    /// Moving the playhead forgets a jump that was waiting on it, and so
    /// does arming a recording.
    #[test]
    fn moving_the_playhead_forgets_the_jump() {
        let t = Transport::new(120.0);
        t.queue_jump(BAR, 0);
        t.set_position(3 * BAR);
        assert_eq!(t.pending_jump(), None);
        t.queue_jump(BAR, 0);
        t.toggle_record();
        assert_eq!(t.pending_jump(), None, "arming the recording kept a jump");
    }
}
