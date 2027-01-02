//! The count-in: bars of click before a take, over a stopped transport.
//!
//! The front end sets it and begins it; the audio thread counts it down
//! block by block in the same exact arithmetic the playhead moves by, and
//! fires the take on the very frame it runs out. The mixer cuts that block
//! at the downbeat and plays the rest of it, and the frames the count used
//! are held back from the advance, so the take's first frame is the one
//! after the last click.

use super::{Transport, ORD};

/// What the countdown fires at zero.
pub(super) const THEN_NOTHING: u32 = 0;
const THEN_PLAY: u32 = 1;
const THEN_LOOP_RECORD: u32 = 2;

/// The countdown's denominator and its numerator per frame at `centibpm`.
fn count_in_rates(sample_rate: u32, centibpm: u32) -> (u128, u128) {
    let den = 6000u128 * u128::from(sample_rate);
    let per = (u128::from(centibpm) * Transport::PPQ as u128).max(1);
    (den, per)
}

impl Transport {
    /// The count-in settings, in the order a press steps through them —
    /// the four every DAW offers.
    pub const COUNT_IN_CHOICES: [u32; 4] = [0, 1, 2, 4];

    /// How many bars of click before recording rolls. 0 = off.
    pub fn count_in_bars(&self) -> u32 {
        self.count_in_bars.load(ORD)
    }

    /// Set the count-in. A value between the choices goes up to the next
    /// (a session's 3 is 4 bars), so whatever a file says is one of them.
    pub fn set_count_in_bars(&self, bars: u32) {
        let bars = Self::COUNT_IN_CHOICES.into_iter().find(|&c| c >= bars).unwrap_or(4);
        self.count_in_bars.store(bars, ORD);
    }

    /// Step the setting one choice on (or back), round at the ends —
    /// off → 1 → 2 → 4 → off — and say where it landed.
    pub fn step_count_in(&self, forward: bool) -> u32 {
        let choices = Self::COUNT_IN_CHOICES;
        let at = choices.iter().position(|&c| c == self.count_in_bars()).unwrap_or(0);
        let next = if forward { (at + 1) % choices.len() } else { (at + choices.len() - 1) % choices.len() };
        self.count_in_bars.store(choices[next], ORD);
        choices[next]
    }

    /// Begin the countdown. The transport stays stopped — no clips play, no
    /// notes record — while the mixer clicks the bars down and then fires
    /// [`Transport::start_loop_record`] or [`Transport::play`] on the audio
    /// thread, on the very frame the count runs out, which is what puts
    /// the first recorded downbeat exactly on the bar. A no-op when the
    /// setting is off.
    ///
    /// `bar_ticks` is one bar in the signature the take starts in, so a
    /// count into a 7/8 counts bars of 7/8. `into_bar` is how far past its
    /// bar line the take starts: the count runs that much longer, so its
    /// clicks fall on the song's own beats and the take comes in on the
    /// grid it is counted on, as Logic and Bitwig count into a playhead
    /// left mid-bar.
    pub fn begin_count_in(&self, then_loop_record: bool, bar_ticks: i64, into_bar: i64) {
        let bars = self.count_in_bars() as i64;
        if bars == 0 {
            return;
        }
        let bar = bar_ticks.max(1);
        let total = bars * bar + into_bar.rem_euclid(bar);
        self.count_in_residual.store(0, ORD);
        self.count_in_total.store(total, ORD);
        self.count_in_then.store(if then_loop_record { THEN_LOOP_RECORD } else { THEN_PLAY }, ORD);
        // Last: the audio thread starts counting the moment it is above
        // zero, and everything it reads with it is in place by then.
        self.count_in_remaining.store(total, ORD);
    }

    pub fn is_counting_in(&self) -> bool {
        self.count_in_remaining.load(ORD) > 0
    }

    pub fn count_in_remaining(&self) -> i64 {
        self.count_in_remaining.load(ORD)
    }

    /// The whole countdown, in ticks, as it was begun.
    pub fn count_in_total_ticks(&self) -> i64 {
        self.count_in_total.load(ORD)
    }

    /// Abandon a running countdown. Nothing was playing or recording, so
    /// there is nothing else to unwind.
    pub fn cancel_count_in(&self) {
        self.count_in_remaining.store(0, ORD);
        self.count_in_then.store(THEN_NOTHING, ORD);
    }

    /// How many frames of countdown are left: the first frame of the take
    /// is this many frames from now. `None` when nothing is counting.
    ///
    /// The same exact arithmetic as [`Transport::advance`] — ticks of
    /// `centibpm × PPQ / (6000 × rate)` a frame, the fraction carried — so
    /// the count lasts its bars to the frame at any block size, where
    /// dropping the fraction each block ran it two per cent slow.
    ///
    /// At `centibpm`, which the caller reads once for the whole callback
    /// (see [`Transport::tempo_centi`]): the callback measures where the
    /// count ends and then burns it in two parts, and both must be at the
    /// one tempo or the parts would not meet.
    pub fn count_in_frames_left(&self, sample_rate: u32, centibpm: u32) -> Option<u64> {
        let remaining = self.count_in_remaining.load(ORD);
        if remaining <= 0 || sample_rate == 0 {
            return None;
        }
        let (den, per) = count_in_rates(sample_rate, centibpm);
        let carried = u128::from(self.count_in_residual.load(ORD)).min(den - 1);
        let owed = (remaining as u128 * den).saturating_sub(carried);
        Some(owed.div_ceil(per).min(u128::from(u64::MAX)) as u64)
    }

    /// Burn one audio block's worth of countdown. Audio thread only.
    /// Returns true on the block the countdown ends — the transport has
    /// already been fired by then, so the caller's next read of `playing`
    /// and `recording` sees the take rolling. The frames the count used of
    /// this block are held back from the next [`Transport::advance`]: the
    /// take starts on the frame after the count, not a block later. The
    /// mixer cuts that block at the downbeat, so the rest of it is played
    /// (see [`Transport::count_in_frames_left`]).
    pub fn consume_count_in(&self, num_samples: u32, sample_rate: u32, centibpm: u32) -> bool {
        let Some(left) = self.count_in_frames_left(sample_rate, centibpm) else {
            return false;
        };
        if left > u64::from(num_samples) {
            let (den, per) = count_in_rates(sample_rate, centibpm);
            let carried = u128::from(self.count_in_residual.load(ORD)).min(den - 1);
            let numer = u128::from(num_samples) * per + carried;
            let delta = (numer / den).min(i64::MAX as u128) as i64;
            self.count_in_residual.store((numer % den) as u64, ORD);
            // Short of the whole count by construction: `left` frames
            // reach it and this block is fewer.
            let remaining = self.count_in_remaining.load(ORD);
            self.count_in_remaining.store(remaining - delta, ORD);
            return false;
        }
        self.count_in_remaining.store(0, ORD);
        self.count_in_residual.store(0, ORD);
        self.played_ahead.store(left as u32, ORD);
        match self.count_in_then.swap(THEN_NOTHING, ORD) {
            THEN_LOOP_RECORD => self.start_loop_record(),
            THEN_PLAY => self.play(),
            _ => {}
        }
        true
    }

    /// The frames of a block that played: all of them, less what the
    /// count-in used of it before it fired, or the mixer moved the playhead
    /// through itself up to a loop's wrap (taken, so once).
    pub(super) fn rolled_frames(&self, num_samples: u32) -> u32 {
        num_samples - self.played_ahead.swap(0, ORD).min(num_samples)
    }

    /// The playhead moved on `frames` frames of the block being played,
    /// ahead of the callback's own advance, which then moves it only by the
    /// rest: the mixer plays a block that goes round the loop as two, the
    /// second starting on the very frame the playhead wraps, so what starts
    /// the loop is heard there and not a block late. Audio thread: no
    /// allocation.
    ///
    /// Called again for a loop shorter than the rest of the block: the
    /// frames already played ahead are set aside while it moves, so each
    /// part moves the playhead by its own frames, and all of them are kept
    /// off the callback's advance.
    pub fn advance_ahead(&self, frames: u32, sample_rate: u32, map: &crate::tempo_map::TempoMap) {
        let ahead = self.played_ahead.swap(0, ORD);
        self.advance_on(frames, sample_rate, map);
        self.played_ahead.store(ahead + frames, ORD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The countdown holds the transport still, then fires the full
    /// loop-record start the moment it runs out — on the audio thread, so
    /// the first recorded downbeat is on the bar, not a UI frame late.
    #[test]
    fn count_in_counts_down_and_then_fires_loop_record() {
        let t = Transport::new(120.0);
        t.set_loop_bars(1, 1);
        t.set_count_in_bars(1);
        t.begin_count_in(true, Transport::PPQ * 4, 0);

        assert!(t.is_counting_in());
        assert!(!t.is_playing(), "the countdown started playback early");
        assert!(!t.is_recording(), "the countdown started recording early");

        let mut fired = false;
        for _ in 0..2000 {
            if t.consume_count_in(256, 44100, t.tempo_centi()) {
                fired = true;
                break;
            }
        }
        assert!(fired, "the countdown never ran out");
        assert!(!t.is_counting_in());
        assert!(t.is_playing() && t.is_recording(), "the take did not roll at zero");
        assert_eq!(t.position_ticks(), t.loop_start(), "the take did not start at the top");
    }

    /// An armed play (space+r then space+p) counts down into plain
    /// playback: the record switch was already thrown by the player.
    #[test]
    fn count_in_can_end_in_plain_play() {
        let t = Transport::new(120.0);
        t.set_count_in_bars(1);
        t.toggle_record(); // the player armed the switch themselves
        t.begin_count_in(false, Transport::PPQ * 4, 0);
        while !t.consume_count_in(1024, 44100, t.tempo_centi()) {}
        assert!(t.is_playing());
        assert!(t.is_recording(), "the armed switch was lost in the countdown");
    }

    /// A cancelled countdown fires nothing, and a setting of zero never
    /// starts one.
    #[test]
    fn count_in_cancel_and_off() {
        let t = Transport::new(120.0);
        t.set_count_in_bars(2);
        t.begin_count_in(true, Transport::PPQ * 4, 0);
        assert!(t.is_counting_in());
        t.cancel_count_in();
        assert!(!t.is_counting_in());
        for _ in 0..100 {
            assert!(!t.consume_count_in(1024, 44100, t.tempo_centi()));
        }
        assert!(!t.is_playing(), "a cancelled countdown still fired");

        t.set_count_in_bars(0);
        t.begin_count_in(true, Transport::PPQ * 4, 0);
        assert!(!t.is_counting_in(), "a zero-bar countdown began");
    }

    /// Off, 1, 2, 4 and round, both ways; and whatever a song file says
    /// lands on one of them — the old files' 0 to 2 unchanged.
    #[test]
    fn the_setting_steps_through_the_four_choices() {
        let t = Transport::new(120.0);
        let forward: Vec<u32> = (0..5).map(|_| t.step_count_in(true)).collect();
        assert_eq!(forward, [1, 2, 4, 0, 1]);
        let back: Vec<u32> = (0..5).map(|_| t.step_count_in(false)).collect();
        assert_eq!(back, [0, 4, 2, 1, 0]);
        for (stored, read) in [(0, 0), (1, 1), (2, 2), (3, 4), (4, 4), (99, 4)] {
            t.set_count_in_bars(stored);
            assert_eq!(t.count_in_bars(), read, "a file's {stored}");
        }
    }

    /// The count lasts its bars to the frame, at every block size and rate
    /// a device hands over: two bars at 120 are 4 s, so 176 400 frames at
    /// 44.1 kHz. Dropping each block's fraction used to run it 2% long.
    /// And the take's first frame is the frame after: the playhead moves
    /// only by the part of the block after the downbeat.
    #[test]
    fn the_count_lasts_its_bars_to_the_frame_and_the_take_starts_on_the_next() {
        for (rate, block) in [(44_100u32, 512u32), (48_000, 470), (48_000, 64), (96_000, 47), (44_100, 4096)] {
            let t = Transport::new(120.0);
            t.set_count_in_bars(2);
            t.toggle_record();
            t.begin_count_in(false, Transport::PPQ * 4, 0);
            let exact = 4 * u64::from(rate);
            let mut frames = 0u64;
            loop {
                let left = t.count_in_frames_left(rate, 12_000).expect("still counting");
                if left <= u64::from(block) {
                    frames += left;
                    assert!(t.consume_count_in(block, rate, 12_000));
                    break;
                }
                assert!(!t.consume_count_in(block, rate, 12_000));
                frames += u64::from(block);
            }
            assert_eq!(frames, exact, "{rate} Hz, {block}-frame blocks");
            // The rest of the block played from the downbeat.
            let lead = (exact % u64::from(block)) as u32;
            let lead = if lead == 0 { block } else { lead };
            t.advance(block, rate);
            let played = block - lead;
            let expected = (u64::from(played) * 12_000 * 960 / (6000 * u64::from(rate))) as i64;
            assert_eq!(t.position_ticks(), expected, "{rate} Hz, {block}: the playhead skipped");
        }
    }

    /// A playhead left mid-bar is counted in on the song's own beats: the
    /// whole bars and then the part of a bar up to it.
    #[test]
    fn a_take_mid_bar_counts_the_bars_and_the_part_bar() {
        let t = Transport::new(120.0);
        t.set_count_in_bars(1);
        t.begin_count_in(false, Transport::PPQ * 4, Transport::PPQ * 4 * 3 + 480);
        assert_eq!(t.count_in_total_ticks(), Transport::PPQ * 4 + 480);
    }
}
