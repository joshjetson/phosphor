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
//! Readings are not all ticks on time. Several can come at once — a USB
//! packet carries a few, a busy driver holds some back and sends them
//! together — and one can come late, or not at all. A burst's readings
//! are counted but tell no time of their own; a reading well past where
//! the next tick belongs ends a gap, and the ticks it spans are counted in
//! (a burst just after it was the tick it was counted ahead for); and no
//! one reading moves the loop by more than a fraction of a tick. So a late
//! tick, a lost one, a held one or a clump of them leaves the count right
//! and the tempo where it was.

use super::fit::Fit;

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

/// The least jitter a clock is taken to have, in microseconds: what the
/// line's own scatter says, but never less, so a clean clock's one late
/// tick is not taken for a change of tempo.
const LEAST_JITTER_US: f64 = 300.0;

/// Ticks the line is fitted through before the loop takes over: two beats.
const FIT_TICKS: u32 = 48;

/// Readings in the line before its spacing is trusted to tell a burst or
/// a gap from jitter.
const TRUST_READINGS: u32 = 8;

/// A reading less than this share of a tick after the one before came
/// with it — a USB packet of several ticks, a driver that held some back —
/// and tells nothing of when its tick was due.
const BURST_SHARE: f64 = 0.5;

/// A reading more than this many ticks past the last one's time is a tick
/// after a missed one (or several): anything less is the one tick, late.
const MISSED_AT: f64 = 1.75;

/// How many ticks back the reading before a gap's end must be: beyond a
/// master slowing by a fifth, short of a late tick (up to three quarters of
/// one) followed by a lost one.
const GAP_SINCE: f64 = 1.25;

/// The most a single reading may move the loop, as a share of a tick: a
/// tick delivered very late says little more than a slightly late one.
const ERROR_SHARE: f64 = 0.3;

/// Readings in a row held back by that limit, all the same way, that make
/// a jump of the master's tempo rather than jitter.
const PINNED_READINGS: u8 = 4;

/// The tempo range followed, as the spacing between ticks: 20 to 400 BPM,
/// with room at the top for a 400 BPM clock's jitter.
const MIN_PERIOD_US: f64 = 60e6 / (420.0 * 24.0);
const MAX_PERIOD_US: f64 = 60e6 / (20.0 * 24.0);

/// No tick for this long, or this many ticks' worth, and the clock is lost.
/// A sixteenth's worth rides out a USB hiccup without a false alarm.
const LOST_US: f64 = 250_000.0;
const LOST_TICKS: f64 = 6.0;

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
    /// Readings in a row that the error limit held back, signed by which
    /// way: see [`PINNED_READINGS`].
    pinned: i8,
    /// Ticks the last reading was counted for past its own: a reading
    /// taken for a tick after a missed one. A burst that follows was that
    /// tick, held back, and is already counted.
    credit: u64,
    /// A Start's time, for the next tick's count: see
    /// [`TickClock::start_count`].
    count_from: Option<f64>,
}

impl TickClock {
    /// A tick arrived at `at`. Answers how many ticks it moves the count
    /// on: one; more when it ends a gap; none when it is a tick already
    /// counted, held back and sent with the one after it.
    ///
    /// Each reading is one of three things. A *burst* — less than half a
    /// tick after the reading before — came in the same packet or was held
    /// with it: it is counted, and its time belongs to the tick it came
    /// with, not its own. A reading well past the next tick's place ends a
    /// gap: the ticks it spans are counted, and it is the last of them. And
    /// an ordinary reading is the next tick, early or late. Only ordinary
    /// readings and gap ends move the timing, each by no more than
    /// [`ERROR_SHARE`] of a tick, so one late or lost tick cannot throw the
    /// tempo.
    pub fn tick(&mut self, at: u64) -> u64 {
        let now = at as f64;
        let since = now - self.heard as f64;
        self.heard = self.heard.max(at);
        if self.count == 0 {
            let mut fit = Fit::starting(now);
            fit.add(now);
            self.fit = Some(fit);
            self.last = now;
            self.count = 1;
            return 1;
        }
        // Too far from the one before to be its neighbour, before the
        // spacing is known: the clock starts again from here.
        if !self.running() && since > MAX_PERIOD_US {
            let mut fit = Fit::starting(now);
            fit.add(now);
            self.fit = Some(fit);
            self.last = now;
            self.count += 1;
            return 1;
        }
        // The spacing is trusted to tell a burst or a gap once the line has
        // a handful of readings: two jittery ticks can put it a sixth out,
        // and a gap read off that would be counted into the line.
        let trusted = self.period().filter(|_| self.fit.is_none_or(|f| f.n >= TRUST_READINGS));
        // A burst is closer to the reading before than jitter could bring
        // two ticks: under half a tick, and under a tick less three times
        // the jitter the loop has measured — under a quarter while the line
        // is drawn, before there is a measure.
        let burst = match trusted {
            Some(p) if self.fit.is_some() => since < p * BURST_SHARE / 2.0,
            Some(p) => since < (p * BURST_SHARE).min(p - 3.0 * self.jitter.sqrt()),
            None => since < MIN_PERIOD_US,
        };
        // The first tick after a Start: counted from the Start's own time,
        // not from a count a burst before it may have run ahead (see
        // [`TickClock::start_count`]). The timing goes on as ever.
        let recount = self.count_from.take().zip(trusted).map(|(from, p)| ((now - from) / p + 0.5).round().max(1.0) as u64);
        if burst {
            return match recount {
                // With the Start and the reading before it: its time is
                // theirs, already in the timing; only the count is its own.
                Some(n) => {
                    self.count += n;
                    self.credit = n - 1;
                    n
                }
                None => self.burst(),
            };
        }
        // A gap is judged from where the next tick belonged; and, so a master
        // slowing down is not taken for one, the reading before must be more
        // than [`GAP_SINCE`] ticks back — not the gap's whole length, since a
        // late tick before a lost one shortens it.
        let elapsed = match trusted {
            Some(p) if (now - self.last) / p > MISSED_AT && since / p > GAP_SINCE => ((now - self.last) / p).round() as u64,
            _ => 1,
        };
        let counted = recount.unwrap_or(elapsed);
        self.credit = counted - 1;
        self.count += counted;
        if let Some(fit) = self.fit.as_mut() {
            fit.index = fit.index.saturating_add(elapsed as u32);
            self.fit_reading(now);
            return counted;
        }
        let p = self.period;
        let predicted = self.last + p * elapsed as f64;
        let raw = now - predicted;
        let error = raw.clamp(-p * ERROR_SHARE, p * ERROR_SHARE);
        // Reading after reading past what one may move it, all one way:
        // not jitter but a master that jumped tempo, further than the loop
        // can follow a fraction of a tick at a time. A line is drawn afresh
        // from here, the old spacing standing until it has two readings.
        let sign: i8 = if raw > 0.0 { 1 } else { -1 };
        let beyond = raw.abs() > (p * ERROR_SHARE).max(3.0 * self.jitter.sqrt());
        self.pinned = match (beyond, self.pinned == 0 || self.pinned.signum() == sign) {
            (true, true) => self.pinned.saturating_add(sign),
            (true, false) => sign,
            (false, _) => 0,
        };
        if self.pinned.unsigned_abs() >= PINNED_READINGS {
            self.pinned = 0;
            let mut fit = Fit::again(now);
            fit.add(now);
            self.fit = Some(fit);
            self.last = now;
            return counted;
        }
        self.watch_drift(error);
        // After a dropout the master may have moved on: the loop opens up
        // to find it again.
        if since > LOST_US.max(LOST_TICKS * p) {
            self.wide = WIDE_TICKS;
        }
        let hz = if self.wide > 0 { WIDE_HZ } else { BANDWIDTH_HZ };
        let (b, c) = crate::out::dll::gains(hz, p / 1e6);
        self.last = predicted + b * error;
        self.period = (p + c * error).clamp(MIN_PERIOD_US, MAX_PERIOD_US);
        counted
    }

    /// A Start or a Continue heard at `at`: the next tick is the first of
    /// the run. A burst held across it may have been counted ahead; the
    /// next tick is counted afresh from `at` instead — it and any ticks it
    /// brings with it, the first of which follows the Start within a tick.
    pub fn start_count(&mut self, at: u64) {
        self.credit = 0;
        self.count_from = Some(at as f64);
    }

    /// A reading that came with the one before it. The tick a gap's end
    /// was counted ahead for, if there is one; otherwise one more tick,
    /// whose time is the one before's — so the reading before moves up to
    /// it while the line is fitted, and the loop's prediction stands in
    /// once it runs.
    fn burst(&mut self) -> u64 {
        if self.credit > 0 {
            self.credit -= 1;
            return 0;
        }
        self.count += 1;
        match self.fit.as_mut() {
            Some(fit) => {
                fit.index = fit.index.saturating_add(1);
                fit.move_up();
                match fit.line() {
                    Some((period, at, _)) if !(fit.again && fit.n < TRUST_READINGS) => {
                        self.period = period.clamp(MIN_PERIOD_US, MAX_PERIOD_US);
                        self.last = at;
                    }
                    _ if self.period > 0.0 => self.last += self.period,
                    _ => {}
                }
            }
            None => self.last += self.period,
        }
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

    /// A reading while the line is fitted, for the tick the line has
    /// reached: into the line unless it lies far off it (a tick badly late,
    /// once there is a line to be far from), the line redrawn, and the loop
    /// handed it once it has run its course — the line's scatter its first
    /// word on the clock's jitter.
    fn fit_reading(&mut self, now: f64) {
        let Some(fit) = self.fit.as_mut() else { return };
        fit.add(now);
        // Drawn again after a jump of tempo, the line of a few readings is
        // rougher than the spacing it replaces: that stands until the line
        // has a handful, the readings themselves marking the place.
        let known = fit.again && fit.n < TRUST_READINGS;
        match fit.line() {
            Some((period, at, _)) if !known => {
                self.period = period.clamp(MIN_PERIOD_US, MAX_PERIOD_US);
                self.last = at;
            }
            _ => self.last = now,
        }
        if fit.n >= FIT_TICKS && self.period > 0.0 {
            let scatter = fit.line().map_or(0.0, |(_, _, s)| s).max(LEAST_JITTER_US);
            self.fit = None;
            self.drift = 0.0;
            self.jitter = scatter * scatter;
            self.wide = 0;
        }
    }

    /// The jitter the readings show, in microseconds, once the loop runs:
    /// how far from the master's pulse a tick arrives, as a spread.
    #[must_use]
    pub fn jitter(&self) -> Option<f64> {
        (self.fit.is_none() && self.running()).then(|| self.jitter.sqrt().max(LEAST_JITTER_US))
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
