//! The tempo the song has actually played at, while it follows a clock.
//!
//! An audio clip is placed by its first tick and then plays at its own
//! rate: how far into it a frame is, is the seconds between that tick and
//! the frame's. With one tempo, or the song's own map, those seconds are
//! fixed. Following a master, the tempo moves a hair now and then as the
//! song keeps in step — and reading the seconds afresh at each new tempo
//! would move every clip that is sounding by the whole of its length so
//! far times the change: a jump of milliseconds in a long recording, for
//! a change nobody could hear. So the song keeps what it played: from the
//! playhead's last jump, each tempo it went at and from which tick. The
//! seconds between two ticks are read off that, and a clip carries on
//! sample after sample through every change, as it would on tape.
//!
//! A jump of the playhead — the loop going round, a locate, a stop —
//! starts the history again: what it held was the way to a place the song
//! has left. Fixed room, filled on the audio thread without allocating;
//! when it is full, the oldest change is let go, which moves only a clip
//! that began before it, and then by that one change.

use super::audio_clips::Clock;

/// How many tempos the history holds. The song changes tempo when it is
/// pulled back into step, every few seconds once locked, and the history
/// starts again at every jump: this is ten minutes and more of following
/// without a loop going round.
const ROOM: usize = 256;

#[derive(Debug, Clone, Copy, Default)]
struct Point {
    /// Where this tempo began, to the fraction of a tick: the block start
    /// it was first played from.
    tick: f64,
    /// The seconds at that tick, from the top of the song: see
    /// [`TempoHistory::seconds_at`].
    seconds: f64,
    centibpm: u32,
}

/// The tempos played since the last jump, oldest first.
#[derive(Debug)]
pub struct TempoHistory {
    points: Box<[Point; ROOM]>,
    len: usize,
    /// Where the next block starts if the playhead runs on without a jump.
    expect: Option<(i64, u64)>,
}

impl Default for TempoHistory {
    fn default() -> Self {
        Self { points: Box::new([Point::default(); ROOM]), len: 0, expect: None }
    }
}

impl TempoHistory {
    /// A block of `frames` at `rate` begins at `(tick, residual)`, at
    /// `centibpm`. A block that does not start where the last one ended
    /// starts the history again; a new tempo is written from the block's
    /// start to the fraction of a tick — where the transport began playing
    /// it — so the block joins the one before to the sample.
    pub fn block(&mut self, (tick, residual): (i64, u64), centibpm: u32, frames: usize, rate: u32) {
        let from = tick as f64 + residual as f64 / (6000.0 * f64::from(rate.max(1)));
        if self.len == 0 || self.expect != Some((tick, residual)) {
            // The song up to here counted at the tempo it starts again at,
            // as a song of that one tempo counts it: so with no change since
            // the history reads exactly as one.
            let seconds = Clock::Steady(centibpm).seconds(tick) + (from - tick as f64) * tick_seconds(centibpm);
            self.points[0] = Point { tick: from, seconds, centibpm };
            self.len = 1;
        } else if self.points[self.len - 1].centibpm != centibpm {
            let seconds = self.seconds_exact(from);
            let last = &mut self.points[self.len - 1];
            if last.tick >= from {
                last.centibpm = centibpm;
            } else {
                if self.len == ROOM {
                    // A walk of the room, but only at a tempo change once
                    // the history has filled — seconds apart at the least,
                    // six kilobytes moved — rather than a ring's
                    // bookkeeping in every lookup.
                    self.points.copy_within(1.., 0);
                    self.len -= 1;
                }
                self.points[self.len] = Point { tick: from, seconds, centibpm };
                self.len += 1;
            }
        }
        // Where the transport lands after this block, with no loop and no
        // jump: its own arithmetic, so a block that follows on matches it
        // to the fraction of a tick.
        self.expect = Some(Clock::Steady(centibpm).advance(tick, residual, frames as u64, rate, None));
    }

    /// Stopped: nothing is kept for the next start.
    pub fn stop(&mut self) {
        self.len = 0;
        self.expect = None;
    }

    /// The point in force at `tick`: the last at or before it, the first
    /// for a tick before them all. A binary search of a few hundred.
    fn point(&self, tick: f64) -> Point {
        let points = &self.points[..self.len.max(1)];
        points[points.partition_point(|p| p.tick <= tick).saturating_sub(1)]
    }

    /// The tempo at `tick`, in hundredths of a BPM.
    #[must_use]
    pub fn centibpm_at(&self, tick: i64) -> u32 {
        self.point(tick as f64).centibpm
    }

    /// The tempo now: the last the history holds.
    #[must_use]
    pub fn current(&self) -> u32 {
        self.points[self.len.saturating_sub(1)].centibpm
    }

    /// Seconds at `tick`, from the top of the song: the tempos played up to
    /// it since the history began, and before that the first tempo carried
    /// back to the top.
    #[must_use]
    pub fn seconds_at(&self, tick: i64) -> f64 {
        self.seconds_exact(tick as f64)
    }

    /// [`TempoHistory::seconds_at`] a place to the fraction of a tick.
    fn seconds_exact(&self, tick: f64) -> f64 {
        let p = self.point(tick);
        p.seconds + (tick - p.tick) * tick_seconds(p.centibpm)
    }
}

/// Seconds a tick is worth at `centibpm`: one tick of a song of that tempo.
fn tick_seconds(centibpm: u32) -> f64 {
    Clock::Steady(centibpm).seconds(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// Blocks of 480 frames at `centibpm` from where the last left off,
    /// answering where the playhead is after them.
    fn play(h: &mut TempoHistory, at: (i64, u64), centibpm: u32, blocks: usize) -> (i64, u64) {
        let mut at = at;
        for _ in 0..blocks {
            h.block(at, centibpm, 480, RATE);
            at = h.expect.unwrap();
        }
        at
    }

    /// One tempo is the one-tempo song: seconds are ticks at it.
    #[test]
    fn one_tempo_reads_as_the_song_of_one_tempo() {
        let mut h = TempoHistory::default();
        play(&mut h, (960, 0), 12_000, 100);
        assert!((h.seconds_at(2880) - h.seconds_at(960) - 1.0).abs() < 1e-12);
        assert_eq!(h.centibpm_at(0), 12_000);
    }

    /// A tempo change keeps the seconds up to it: a clip begun before it
    /// is as far in as it was, and goes on at the new tempo from there.
    #[test]
    fn a_change_keeps_the_time_already_played() {
        let mut h = TempoHistory::default();
        let at = play(&mut h, (0, 0), 12_000, 100);
        let before = h.seconds_at(at.0);
        play(&mut h, at, 12_100, 100);
        assert!((h.seconds_at(at.0) - before).abs() < 1e-12, "the time already played moved");
        let later = h.seconds_at(at.0 + 1 + 968) - h.seconds_at(at.0 + 1);
        assert!((later - 0.5).abs() < 1e-9, "the new tempo reads {later}");
    }

    /// A jump starts again; a full history lets its oldest change go.
    #[test]
    fn a_jump_starts_again_and_a_full_history_keeps_the_newest() {
        let mut h = TempoHistory::default();
        let mut at = (0, 0);
        for i in 0..(ROOM as u32 + 10) {
            at = play(&mut h, at, 12_000 + i % 2, 2);
        }
        assert_eq!(h.len, ROOM);
        assert_eq!(h.current(), 12_000 + (ROOM as u32 + 9) % 2);
        h.block((0, 0), 9_000, 480, RATE);
        assert_eq!(h.len, 1);
        assert_eq!(h.centibpm_at(50_000), 9_000);
    }
}
