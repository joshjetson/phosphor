//! When the master's ticks really are, with the cable's jitter filtered
//! out, and the tempo they make.
//!
//! Two stages. A fresh clock is read by fitting a straight line through
//! its first two beats of ticks, as they come: the best line through the
//! readings there are, redrawn at each. Two jittery ticks give the tempo
//! to a few per cent, but a line's error falls faster than the readings
//! grow (as their count to the power one and a half), so a beat of them
//! gives it to a fraction of a BPM.
//! Then the same loop as [`crate::out::dll`] (Fons Adriaensen, "Using a
//! DLL to filter time", 2005) takes over from the line, run once a tick:
//! each tick predicted from the last and the spacing, both moved a little
//! towards the reading. Narrow, so a locked clock ignores the millisecond a
//! USB frame moves a tick; opened up for a while when the master really
//! changes tempo ([`DRIFT_TICKS`]).
//!
//! A reading a whole tick or more late is not jitter but ticks missed — a
//! dropout, or the master paused its clock: the count takes the missing
//! ones in (the spacing says how many), and a line is fitted afresh from
//! there, the old spacing standing until it has two readings.

/// The loop's bandwidth once locked, in hertz. Measured against a clock
/// with ±2 ms of jitter: see the tests.
const BANDWIDTH_HZ: f64 = 0.15;

/// Jitter is as often early as late; a change of tempo makes every reading
/// late, or every one early. The readings' error is averaged over about a
/// beat, and when that average strays further from zero than the jitter
/// could carry it — [`DRIFT_SIGMAS`] times what the jitter leaves in such
/// an average, and never under [`DRIFT_FLOOR_US`] — the master has
/// changed tempo: the loop runs wide for two beats to catch it up, rather
/// than taking the narrow loop's seconds.
const DRIFT_TICKS: f64 = 24.0;
const DRIFT_SIGMAS: f64 = 5.0;
const DRIFT_FLOOR_US: f64 = 250.0;
const WIDE_HZ: f64 = 1.0;
const WIDE_TICKS: u32 = 48;

/// The jitter assumed of a clock just locked, in microseconds, until its
/// own readings have said what it is: on the high side, so a fresh clock
/// is not taken for one changing tempo.
const FIRST_JITTER_US: f64 = 2_000.0;

/// Ticks the line is fitted through before the loop takes over: two beats.
const FIT_TICKS: u32 = 48;

/// The tempo range followed, as the spacing between ticks: 20 to 400 BPM.
const MIN_PERIOD_US: f64 = 60e6 / (400.0 * 24.0);
const MAX_PERIOD_US: f64 = 60e6 / (20.0 * 24.0);

/// No tick for this long, or this many ticks' worth, and the clock is lost.
/// A sixteenth's worth rides out a USB hiccup without a false alarm.
const LOST_US: f64 = 250_000.0;
const LOST_TICKS: f64 = 6.0;

/// The line through the first ticks of a lock: running sums for a least
/// squares fit of time against tick number, times from the first tick's.
#[derive(Debug, Clone, Copy, Default)]
struct Fit {
    first: f64,
    n: u32,
    sum_k: f64,
    sum_t: f64,
    sum_kk: f64,
    sum_kt: f64,
}

impl Fit {
    fn starting(at: f64) -> Self {
        Self { first: at, ..Self::default() }
    }

    /// A reading at `at`; answers the line's spacing and its time for this
    /// tick, once two readings give a line.
    fn add(&mut self, at: f64) -> Option<(f64, f64)> {
        let k = f64::from(self.n);
        let t = at - self.first;
        self.n += 1;
        self.sum_k += k;
        self.sum_t += t;
        self.sum_kk += k * k;
        self.sum_kt += k * t;
        let n = f64::from(self.n);
        let spread = n * self.sum_kk - self.sum_k * self.sum_k;
        if self.n < 2 || spread <= 0.0 {
            return None;
        }
        let period = (n * self.sum_kt - self.sum_k * self.sum_t) / spread;
        let intercept = (self.sum_t - period * self.sum_k) / n;
        Some((period, self.first + intercept + period * k))
    }
}

/// The ticks' timing, and the ticks counted.
#[derive(Debug, Clone, Copy, Default)]
pub struct TickClock {
    /// Fitting the line, until it has [`FIT_TICKS`]; `None` once the loop
    /// runs — and before any tick.
    fit: Option<Fit>,
    /// When the last tick was, filtered, in microseconds.
    last: f64,
    /// Microseconds a tick; 0 until two ticks have said it.
    period: f64,
    /// When the last tick arrived, unfiltered: what a dropout is timed from.
    heard: u64,
    /// Ticks counted since the clock was first heard, the ones a gap
    /// swallowed included.
    count: u64,
    /// The readings' error averaged over about a beat, and its square:
    /// see [`DRIFT_TICKS`].
    drift: f64,
    jitter: f64,
    /// Ticks the loop still runs wide for, after a change of tempo.
    wide: u32,
}

impl TickClock {
    /// A tick arrived at `at`. Answers how many ticks it moves the count
    /// on: one, or more when it ends a gap.
    pub fn tick(&mut self, at: u64) -> u64 {
        self.heard = at;
        let now = at as f64;
        if self.count == 0 {
            self.fit = Some(Fit::starting(now));
        } else if self.running() {
            let elapsed = ((now - self.last) / self.period).round();
            if elapsed >= 2.0 {
                // Ticks were missed: counted in, and the line fitted again
                // from here, at the spacing it had until it has two.
                let missed = elapsed as u64;
                self.count += missed;
                self.last = now;
                self.fit = Some(Fit::starting(now));
                self.fit_reading(now);
                return missed;
            }
        } else if now - self.last > MAX_PERIOD_US {
            // A first tick long ago is not this one's neighbour: the clock
            // starts from here.
            self.fit = Some(Fit::starting(now));
        }
        self.count += 1;
        if self.fit.is_some() {
            self.fit_reading(now);
            return 1;
        }
        let predicted = self.last + self.period;
        let error = now - predicted;
        self.watch_drift(error);
        let hz = if self.wide > 0 { WIDE_HZ } else { BANDWIDTH_HZ };
        let (b, c) = crate::out::dll::gains(hz, self.period / 1e6);
        self.last = predicted + b * error;
        self.period = (self.period + c * error).clamp(MIN_PERIOD_US, MAX_PERIOD_US);
        1
    }

    /// One reading's error, into the beat's average: a tempo change widens
    /// the loop for a while. See [`DRIFT_TICKS`].
    fn watch_drift(&mut self, error: f64) {
        self.wide = self.wide.saturating_sub(1);
        self.drift += (error - self.drift) / DRIFT_TICKS;
        self.jitter += (error * error - self.jitter) / DRIFT_TICKS;
        // What jitter alone leaves in the average: its spread over the
        // average's reach.
        let carried = (self.jitter / (2.0 * DRIFT_TICKS - 1.0)).sqrt();
        if self.wide == 0 && self.drift.abs() > (DRIFT_SIGMAS * carried).max(DRIFT_FLOOR_US) {
            self.wide = WIDE_TICKS;
            self.drift = 0.0;
        }
    }

    /// A reading while the line is fitted: the line redrawn, and the loop
    /// handed it once it has run its course.
    fn fit_reading(&mut self, now: f64) {
        let Some(fit) = self.fit.as_mut() else { return };
        self.last = now;
        if let Some((period, at)) = fit.add(now) {
            if (MIN_PERIOD_US..=MAX_PERIOD_US).contains(&period) {
                self.period = period;
                self.last = at;
            }
        }
        if fit.n >= FIT_TICKS && self.running() {
            self.fit = None;
            self.drift = 0.0;
            self.jitter = FIRST_JITTER_US * FIRST_JITTER_US;
            self.wide = 0;
        }
    }

    /// Whether the spacing is known: two ticks have come.
    #[must_use]
    pub fn running(&self) -> bool {
        self.period > 0.0
    }

    /// Microseconds a tick, once known.
    #[must_use]
    pub fn period(&self) -> Option<f64> {
        self.running().then_some(self.period)
    }

    /// The tempo, in hundredths of a BPM, once known.
    #[must_use]
    pub fn centibpm(&self) -> Option<u32> {
        self.period().map(|p| (60e6 * 100.0 / (p * 24.0)).round() as u32)
    }

    /// When the last tick was, filtered.
    #[must_use]
    pub fn last(&self) -> f64 {
        self.last
    }

    /// Ticks counted so far.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    /// How far past the last tick `t` is, in ticks: a fraction between
    /// ticks, more while the clock is lost and the song rides on at the
    /// last spacing. Zero before the spacing is known.
    #[must_use]
    pub fn since_last(&self, t: f64) -> f64 {
        match self.period() {
            Some(p) => (t - self.last) / p,
            None => 0.0,
        }
    }

    /// Whether, at `now`, the ticks have stopped coming: none for a
    /// sixteenth's worth of them or a quarter of a second, whichever is
    /// longer. Only a clock whose spacing is known can be lost.
    #[must_use]
    pub fn lost(&self, now: u64) -> bool {
        self.running() && (now.saturating_sub(self.heard) as f64) > LOST_US.max(LOST_TICKS * self.period)
    }

    /// Forget everything: following turned off, or onto another port.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
