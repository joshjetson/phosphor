//! The sparks a struck note throws in the piano roll: a spray of short
//! streaks bursting out from the note's start — harder notes throw more —
//! drifting down as they slow and fading, so the eye sees where the music
//! is landing without hunting for the playhead.
//!
//! A fixed pool, written round like a ring: a new spark takes the oldest
//! slot, so a busy part never holds more than [`POOL`] and never
//! allocates. Each spark remembers where it was thrown from — the note's
//! pitch and its start in the clip — and which way, and works out where
//! it is from its age when drawn, so nothing moves sparks between frames.

/// The most sparks alive at once.
pub const POOL: usize = 256;

/// How long a spark lives, in milliseconds.
pub const LIFE_MS: u64 = 400;

/// How long a spark burns at full brightness before it fades.
pub const BRIGHT_MS: u64 = 120;

/// The most notes one frame throws sparks for: a chord of eight.
pub const MOST_STRIKES: usize = 8;

/// The least time between two bursts on one pitch: a fast hat line throws
/// a burst a hit at 100 ms, rather than a fog.
pub const ROW_GAP_MS: u64 = 100;

/// How far a spark has dropped by the end of its life, in rows: the
/// slight fall of something thrown.
const FALL_ROWS: f32 = 1.2;

/// How big a burst is: the sparks a note at full velocity throws, and how
/// far they fly, the least and the most, in cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    pub count: usize,
    pub reach: (f32, f32),
}

impl Burst {
    /// The sparks a note struck at `velocity` throws: from 40% of the
    /// burst for the softest to all of it for the hardest, never none.
    #[must_use]
    pub fn count_for(self, velocity: u8) -> usize {
        let share = 0.4 + 0.6 * f32::from(velocity.min(127)) / 127.0;
        ((self.count as f32 * share).round() as usize).max(1)
    }
}

/// One spark: where it was thrown from and which way it flies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spark {
    /// The struck note's pitch: its row on the roll.
    pub pitch: u8,
    /// The struck note's start in the clip's content: its column.
    pub tick: i64,
    /// How far it flies over its life, in cells across and rows down.
    pub reach: (f32, f32),
    /// When it was thrown.
    pub born_ms: u64,
}

impl Spark {
    /// How far through its life it is at `now_ms`, 0 to 1, or `None` once
    /// it has burned out, or before it was thrown.
    #[must_use]
    pub fn age(&self, now_ms: u64) -> Option<f32> {
        let lived = now_ms.checked_sub(self.born_ms)?;
        (lived < LIFE_MS).then(|| lived as f32 / LIFE_MS as f32)
    }

    /// Where it is at `now_ms`, in cells from where it was thrown: fast at
    /// first and slowing, as a spark does, and dropping as it slows.
    #[must_use]
    pub fn offset(&self, now_ms: u64) -> Option<(f32, f32)> {
        let age = self.age(now_ms)?;
        let travel = 1.0 - (1.0 - age) * (1.0 - age);
        Some((self.reach.0 * travel, self.reach.1 * travel + FALL_ROWS * age * age))
    }

    /// How bright it is at `now_ms`, 100 to 0 percent: full for the first
    /// [`BRIGHT_MS`], then fading to nothing.
    #[must_use]
    pub fn brightness(&self, now_ms: u64) -> u16 {
        let lived = now_ms.saturating_sub(self.born_ms);
        if lived <= BRIGHT_MS {
            100
        } else {
            let left = LIFE_MS.saturating_sub(lived);
            (left * 100 / (LIFE_MS - BRIGHT_MS)) as u16
        }
    }
}

/// The pool.
#[derive(Debug, Clone)]
pub struct Sparks {
    pool: [Option<Spark>; POOL],
    /// The slot the next spark takes: the oldest.
    next: usize,
    /// When each pitch last threw a burst.
    last_burst: [u64; 128],
    /// A cheap scatter, so no two bursts look alike.
    seed: u32,
}

impl Default for Sparks {
    fn default() -> Self {
        Self { pool: [None; POOL], next: 0, last_burst: [0; 128], seed: 0x9E37_79B9 }
    }
}

impl Sparks {
    /// A burst of `count` sparks flying `burst.reach` from the note
    /// `pitch` starting at `tick`, unless that pitch threw one in the last
    /// [`ROW_GAP_MS`]. Answers whether it threw.
    pub fn strike(&mut self, pitch: u8, tick: i64, count: usize, burst: Burst, now_ms: u64) -> bool {
        let pitch = pitch & 0x7F;
        let last = self.last_burst[usize::from(pitch)];
        if count == 0 || (last != 0 && now_ms.saturating_sub(last) < ROW_GAP_MS) {
            return false;
        }
        self.last_burst[usize::from(pitch)] = now_ms.max(1);
        let (least, most) = burst.reach;
        for i in 0..count {
            // Spread round the circle, each a little off its share. Rows
            // are about twice as tall as cells are wide, so the spray
            // reaches fewer rows than cells — but enough to climb out of
            // a chord's rows into the grid above and below it.
            let turn = (i as f32 + self.scatter()) / count as f32 * std::f32::consts::TAU;
            let speed = least + (most - least) * self.scatter();
            self.pool[self.next] = Some(Spark { pitch, tick, reach: (turn.cos() * speed, turn.sin() * speed * 0.7), born_ms: now_ms });
            self.next = (self.next + 1) % POOL;
        }
        true
    }

    /// The sparks alive at `now_ms`.
    pub fn live(&self, now_ms: u64) -> impl Iterator<Item = &Spark> + '_ {
        self.pool.iter().flatten().filter(move |s| s.age(now_ms).is_some())
    }

    /// Put every spark out: the roll changed to another clip.
    pub fn clear(&mut self) {
        self.pool = [None; POOL];
        self.last_burst = [0; 128];
    }

    /// A number from 0 to 1, a step of a xorshift.
    fn scatter(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BURST: Burst = Burst { count: 12, reach: (6.0, 10.0) };

    /// However many notes strike, the pool holds [`POOL`] and the newest
    /// take the oldest's places.
    #[test]
    fn the_pool_is_bounded_and_the_oldest_go_first() {
        let mut sparks = Sparks::default();
        for pitch in 0..40u8 {
            assert!(sparks.strike(pitch, 0, 12, BURST, 1_000));
        }
        assert_eq!(sparks.live(1_000).count(), POOL);
        sparks.strike(100, 960, 12, BURST, 1_010);
        assert_eq!(sparks.live(1_010).count(), POOL);
        assert_eq!(sparks.live(1_010).filter(|s| s.pitch == 100).count(), 12);
    }

    /// A spark flies out several cells, drops, dims and burns out at the
    /// end of its life; one pitch throws at most one burst every
    /// [`ROW_GAP_MS`]; a harder note throws more.
    #[test]
    fn a_spark_flies_falls_fades_and_goes() {
        let mut sparks = Sparks::default();
        assert!(sparks.strike(60, 480, 3, BURST, 2_000));
        assert!(!sparks.strike(60, 600, 3, BURST, 2_050), "a second burst inside the gap");
        let s = *sparks.live(2_000).next().unwrap();
        assert_eq!(s.offset(2_000), Some((0.0, 0.0)));
        let (x, y) = s.offset(2_000 + LIFE_MS - 1).unwrap();
        assert!(x.hypot(y) > 2.5, "the spark did not fly");
        let fell = s.offset(2_000 + LIFE_MS - 1).unwrap().1 - s.reach.1 * 0.999;
        assert!(fell > 1.0, "the spark did not drop");
        assert_eq!(s.brightness(2_050), 100);
        assert!(s.brightness(2_000 + LIFE_MS - 60) < 30);
        assert_eq!(sparks.live(2_000 + LIFE_MS).count(), 0);
        assert!(sparks.strike(60, 600, 3, BURST, 2_000 + ROW_GAP_MS));
        assert!(BURST.count_for(127) > BURST.count_for(40));
        assert_eq!(BURST.count_for(127), 12);
        assert!(BURST.count_for(0) >= 1);
    }
}
