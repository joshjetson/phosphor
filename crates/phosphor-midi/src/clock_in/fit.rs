//! The straight line through a fresh clock's first ticks: running sums for
//! a least squares fit of time against tick number, so each reading
//! redraws it in a handful of sums. See [`super::tick_clock`].

/// The line, and the readings in it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Fit {
    /// The first reading's time: every time is held from it, so the sums
    /// stay small.
    first: f64,
    /// Readings in the line.
    pub(super) n: u32,
    /// The tick number the clock has reached since the line began.
    pub(super) index: u32,
    /// The last reading in the line, by its tick number and time.
    latest: Option<(u32, f64)>,
    /// Drawn again after a jump of tempo, with a spacing already known.
    pub(super) again: bool,
    sum_k: f64,
    sum_t: f64,
    sum_kk: f64,
    sum_kt: f64,
    sum_tt: f64,
}

impl Fit {
    pub(super) fn starting(at: f64) -> Self {
        Self { first: at, ..Self::default() }
    }

    /// A line drawn again from `at` after a jump of tempo.
    pub(super) fn again(at: f64) -> Self {
        Self { again: true, ..Self::starting(at) }
    }

    /// Put a reading into the sums, or take one out (`sign` -1).
    fn sums(&mut self, k: u32, at: f64, sign: f64) {
        let (k, t) = (f64::from(k), at - self.first);
        self.sum_k += sign * k;
        self.sum_t += sign * t;
        self.sum_kk += sign * k * k;
        self.sum_kt += sign * k * t;
        self.sum_tt += sign * t * t;
    }

    /// The reading at `at` is tick `index`'s.
    pub(super) fn add(&mut self, at: f64) {
        self.sums(self.index, at, 1.0);
        self.n = self.n.saturating_add(1);
        self.latest = Some((self.index, at));
    }

    /// A tick came with the last reading: that reading's time is the
    /// newer tick's — ticks held back are sent when the last of them is
    /// due — so it moves up one.
    pub(super) fn move_up(&mut self) {
        if let Some((k, at)) = self.latest.filter(|&(k, _)| k + 1 == self.index) {
            self.sums(k, at, -1.0);
            self.sums(k + 1, at, 1.0);
            self.latest = Some((k + 1, at));
        }
    }

    /// The line's spacing and its time for the tick reached, once two
    /// readings give a line, and the readings' scatter about it.
    pub(super) fn line(&self) -> Option<(f64, f64, f64)> {
        if self.n < 2 {
            return None;
        }
        let n = f64::from(self.n);
        let kk = self.sum_kk - self.sum_k * self.sum_k / n;
        if kk <= 0.0 {
            return None;
        }
        let kt = self.sum_kt - self.sum_k * self.sum_t / n;
        let tt = self.sum_tt - self.sum_t * self.sum_t / n;
        let period = kt / kk;
        let intercept = (self.sum_t - period * self.sum_k) / n;
        let scatter = if self.n > 2 { ((tt - kt * kt / kk) / (n - 2.0)).max(0.0).sqrt() } else { 0.0 };
        Some((period, self.first + intercept + period * f64::from(self.index), scatter))
    }
}
