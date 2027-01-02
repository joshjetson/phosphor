//! The pitch of a voice, as it sings: one detector for everything in the
//! crate that needs a voice's pitch — the vocoder's following carriers,
//! Tune, and the take editor ([`crate::retune`]).
//!
//! # Three ways of listening, one front end
//!
//! All low-pass the voice, decimate it to a coarse rate and search there,
//! then refine the period at the full rate — the difference function over
//! a few lags round the coarse period and a parabola through its floor —
//! so a 1 kHz tone, a handful of coarse samples long, is told to within a
//! few cents rather than a few percent ([`front`]).
//!
//! * **Follow** ([`PitchTracker::follower`]), the vocoder's: YIN (de
//!   Cheveigné and Kawahara, 2002) on a 40 ms window every 5 ms, 50 Hz to
//!   1 kHz, at 8 kHz — the first dip of the normalised difference under
//!   0.15, followed down to its floor. A window without one is unvoiced
//!   and the last confident pitch is kept, as a singer's pitch is kept
//!   through a breath.
//! * **Track** ([`PitchTracker::tracker`]), Tune's: a reading every
//!   128 samples at 48 kHz (2.67 ms), at 12 kHz, over a range the caller
//!   names. Locked on a voice it compares the newest period with the one
//!   before it ([`cycle`]) — the lag is a period or two, 4 ms on a high
//!   voice — and when that fails it searches afresh with YIN over one
//!   longest period, preferring the candidate nearest the last pitch
//!   ([`yin`]). That preference is the cure for YIN's octave errors on a
//!   high voice: 14.7 % of a female /a/ around E4 read an octave low with
//!   the plain first-dip rule, 0.1 % with the preference (measured on the
//!   synthetic voices the tests sing).
//! * **A whole take** ([`offline`]), the take editor's: the tracker's rate,
//!   hop and front, but every hop heard on a window centred on it, every
//!   plausible period kept, and the path through them chosen afterwards
//!   with the whole take as look-ahead ([`path`]). Offline, allocating.
//!
//! The live two make every buffer when the tracker is made; a sample's
//! work is fixed.

mod cycle;
mod front;
pub(crate) mod offline;
mod path;
#[cfg(test)]
mod tests;
mod yin;

use front::Front;

/// One reading, at the end of a hop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reading {
    /// The pitch heard, hertz, when the hop was voiced.
    pub hz: Option<f64>,
    /// How periodic the best candidate was, 0 to 1: one minus the
    /// normalised difference at its lag. High for a voice, middling for a
    /// chord, near nothing for noise and silence.
    pub clarity: f64,
}

/// Which way the tracker listens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Follow,
    Track,
}

/// The follower's window and hop, seconds, range, hertz, and coarse rate.
const FOLLOW_WINDOW_S: f64 = 0.040;
const FOLLOW_HOP_S: f64 = 0.005;
const FOLLOW_LOWEST_HZ: f64 = 50.0;
const FOLLOW_HIGHEST_HZ: f64 = 1_000.0;
const FOLLOW_COARSE_HZ: f64 = 8_000.0;

/// The tracker's hop: 128 samples at 48 kHz, the same time at any rate.
const TRACK_HOP_S: f64 = 128.0 / 48_000.0;
const TRACK_COARSE_HZ: f64 = 12_000.0;

/// The pitch detector, sized for one rate and one range.
#[derive(Debug, Clone)]
pub(crate) struct PitchTracker {
    way: Way,
    front: Front,
    /// The range, hertz.
    lowest: f64,
    highest: f64,
    /// The search window and the longest and shortest lags, coarse samples.
    window: usize,
    longest: usize,
    shortest: usize,
    /// The window at the full rate, for the follower's refinement.
    window_full: usize,
    longest_full: usize,
    /// The least a window's energy (a sum, follower; a mean, tracker) may
    /// be and still be heard.
    gate: f64,
    /// Scratch for the difference functions, sized once.
    diff: Vec<f64>,
    hop: usize,
    until_update: usize,
    /// Samples pushed: the clock the tracker's "recently" is measured on.
    clock: u64,
    /// The last confident pitch, hertz; whether the last hop was voiced;
    /// the last voiced period in coarse samples and when it was heard.
    pitch: Option<f64>,
    voiced: bool,
    period: f64,
    voiced_at: u64,
    /// A new note read once, coarse samples, waiting for a second reading.
    pending: Option<f64>,
    /// When the voice last came in after a gap.
    onset_at: u64,
}

impl PitchTracker {
    /// The vocoder's follower: YIN over 40 ms every 5 ms, 50 Hz to 1 kHz.
    pub fn follower(sample_rate: f64) -> Self {
        let (fs, decimate, coarse_rate) = Front::rates(sample_rate, FOLLOW_COARSE_HZ);
        let window = (FOLLOW_WINDOW_S * coarse_rate).round() as usize;
        let window_full = (FOLLOW_WINDOW_S * fs).round() as usize;
        let longest = (coarse_rate / FOLLOW_LOWEST_HZ).ceil() as usize + 2;
        let longest_full = (fs / FOLLOW_LOWEST_HZ).ceil() as usize + 2 * decimate + 2;
        let hop = ((FOLLOW_HOP_S * fs).round() as usize).max(1);
        Self {
            way: Way::Follow,
            front: Front::new(fs, decimate, window_full + longest_full + 1, window + longest + 1),
            lowest: FOLLOW_LOWEST_HZ,
            highest: FOLLOW_HIGHEST_HZ,
            window,
            longest,
            shortest: ((coarse_rate / FOLLOW_HIGHEST_HZ).floor() as usize).max(2),
            window_full,
            longest_full,
            gate: 1.0e-9,
            diff: vec![0.0; longest + 2],
            hop,
            until_update: hop,
            clock: 0,
            pitch: None,
            voiced: false,
            period: 0.0,
            voiced_at: 0,
            pending: None,
            onset_at: 0,
        }
    }

    /// Tune's tracker, for a voice between `lowest` and `highest` hertz.
    pub fn tracker(sample_rate: f64, lowest: f64, highest: f64) -> Self {
        let (fs, decimate, coarse_rate) = Front::rates(sample_rate, TRACK_COARSE_HZ);
        let longest = (coarse_rate / lowest).ceil() as usize + 1;
        // One longest period: the acquiring search's window.
        let window = (coarse_rate / lowest).ceil() as usize;
        let refine = yin::refine_window(window, decimate).max(cycle::refine_window(longest, decimate));
        // The refinements read a window and a lag back; the lock's full-rate
        // match, two periods a lag past the longest.
        let full = (refine + (longest + 4) * decimate + 8).max((window + longest + 2) * decimate);
        let hop = ((TRACK_HOP_S * fs).round() as usize).max(1);
        Self {
            way: Way::Track,
            // The search reads a window and a longest lag and one more; the
            // lock, two periods a lag past the longest.
            front: Front::new(fs, decimate, full, window + longest + 4),
            lowest,
            highest,
            window,
            longest,
            shortest: ((coarse_rate / highest).floor() as usize).max(2),
            window_full: 0,
            longest_full: 0,
            // About −60 dBFS RMS.
            gate: 1.0e-6,
            diff: vec![0.0; longest + 3],
            hop,
            until_update: hop,
            clock: 0,
            pitch: None,
            voiced: false,
            period: 0.0,
            voiced_at: 0,
            pending: None,
            onset_at: 0,
        }
    }

    /// Forget the voice and its pitch.
    pub fn reset(&mut self) {
        self.front.reset();
        self.until_update = self.hop;
        self.clock = 0;
        self.pitch = None;
        self.voiced = false;
        self.period = 0.0;
        self.voiced_at = 0;
        self.pending = None;
        self.onset_at = 0;
    }

    /// One sample of the voice, and a reading when it ends a hop. Real
    /// time: fixed work a sample, a search a hop.
    #[inline]
    pub fn push(&mut self, x: f64) -> Option<Reading> {
        self.front.push(x);
        // The tracker comes to rest in silence; the follower, whose sound
        // old songs keep to the bit, never let its tails go and still
        // does not.
        if x == 0.0 && self.way == Way::Track {
            self.front.settle();
        }
        self.clock += 1;
        self.until_update -= 1;
        if self.until_update > 0 {
            return None;
        }
        self.until_update = self.hop;
        if !self.front.is_full() {
            return match self.way {
                Way::Follow => None,
                Way::Track => Some(Reading { hz: None, clarity: 0.0 }),
            };
        }
        Some(match self.way {
            Way::Follow => self.follow(),
            Way::Track => self.track(),
        })
    }

    /// `frames` of silence into a tracker that has heard nothing but
    /// silence for longer than it remembers: see [`Self::is_silent`]. What
    /// pushing them would do; answers how many hops ended, each of whose
    /// readings would have heard nothing.
    pub fn rest(&mut self, frames: usize) -> usize {
        self.front.rest(frames);
        self.clock += frames as u64;
        let mut left = frames;
        let mut hops = 0;
        while left >= self.until_update {
            left -= self.until_update;
            self.until_update = self.hop;
            hops += 1;
        }
        self.until_update -= left;
        self.voiced = false;
        self.pending = None;
        hops
    }

    /// Whether it holds nothing but silence, so silence in changes nothing
    /// but where it stands: the last pitch long gone.
    pub fn is_silent(&self) -> bool {
        self.front.is_silent() && !self.voiced && self.clock.saturating_sub(self.voiced_at) > yin::RECENT_S.max(cycle::RECENT_S).mul_add(self.front.full_rate, 1.0) as u64
    }

    /// The last confident pitch, hertz.
    pub fn pitch(&self) -> Option<f64> {
        self.pitch
    }

    /// Samples between readings.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// Whether the last window was voiced.
    #[cfg(test)]
    pub fn voiced(&self) -> bool {
        self.voiced
    }

    /// The follower's update: YIN's first dip over the newest window.
    fn follow(&mut self) -> Reading {
        let Some((coarse, dip)) = yin::first_dip(self) else {
            self.voiced = false;
            return Reading { hz: None, clarity: 0.0 };
        };
        // The window is the oldest samples of the ring at the full rate,
        // compared against the ones after them.
        let centre = coarse * self.front.decimate;
        let reach = self.front.decimate + 1;
        let lags = (centre.saturating_sub(reach).max(2), (centre + reach).min(self.longest_full - 1));
        let period = self.front.refine(lags, self.window_full, self.window_full + self.longest_full - 1);
        let hz = self.front.full_rate / period;
        if (self.lowest * 0.9..=self.highest * 1.1).contains(&hz) {
            self.pitch = Some(hz);
            self.voiced = true;
        } else {
            self.voiced = false;
        }
        Reading { hz: self.voiced.then_some(hz), clarity: 1.0 - dip }
    }

    /// The tracker's update: the locked cycle while it holds, a search
    /// with continuity when it does not.
    fn track(&mut self) -> Reading {
        let span = self.window + self.longest;
        let mut energy = 0.0;
        for back in 0..span {
            energy += self.front.coarse_at(back).powi(2);
        }
        if energy / span as f64 <= self.gate {
            self.voiced = false;
            self.pending = None;
            return Reading { hz: None, clarity: 0.0 };
        }
        if let Some(reading) = cycle::locked(self) {
            return reading;
        }
        yin::search(self)
    }

    /// A voiced reading of `period` full-rate samples with difference `dip`
    /// — said once it is believed. A reading that is a new note, coming in
    /// from silence or a jump of more than a quarter tone from the last,
    /// must be read again the next hop before it is said: a voice's first
    /// cycles, and a vowel whose first formant rings near twice its pitch,
    /// give a hop or two of a wrong note that one more look sees through.
    /// Meanwhile the hop is unvoiced, a hop's lag on a new note.
    fn heard(&mut self, period: f64, dip: f64) -> Reading {
        let coarse = period / self.front.decimate as f64;
        let near = |a: f64, b: f64| (a / b).log2().abs() < AGREE_OCTAVES;
        // Half the period is the same note an octave up: the lock moving off
        // twice the period it slipped onto, said at once. The other way, an
        // octave down, is the slip itself, and waits like a new note.
        let continues = self.voiced && self.period > 0.0 && (near(coarse, self.period) || near(2.0 * coarse, self.period));
        let confirmed = self.pending.is_some_and(|p| near(coarse, p));
        if !continues && !confirmed {
            self.pending = Some(coarse);
            self.voiced = false;
            return Reading { hz: None, clarity: 1.0 - dip };
        }
        self.pending = None;
        // A voice coming in after a gap: its first cycles ring through
        // the formants before the folds settle, and a reading then is
        // said only if it is clear. The tracking goes on underneath.
        if self.clock.saturating_sub(self.voiced_at) > (ONSET_GAP_S * self.front.full_rate) as u64 {
            self.onset_at = self.clock;
        }
        let settling = self.clock - self.onset_at < (ONSET_S * self.front.full_rate) as u64;
        let hz = self.front.full_rate / period;
        self.pitch = Some(hz);
        self.voiced = true;
        self.period = coarse;
        self.voiced_at = self.clock;
        let said = !settling || dip <= ONSET_DIP;
        Reading { hz: said.then_some(hz), clarity: 1.0 - dip }
    }
}

/// How near two readings must be to be the same note, in octaves: a
/// quarter tone.
const AGREE_OCTAVES: f64 = 0.5 / 12.0;

/// A voice that was silent or unvoiced this long, seconds, is coming in
/// afresh; for its first `ONSET_S` a reading is said only if its
/// normalised difference is under `ONSET_DIP`.
const ONSET_GAP_S: f64 = 0.020;
const ONSET_S: f64 = 0.030;
const ONSET_DIP: f64 = 0.08;

/// A parabola's vertex through three equally spaced values, as an offset
/// from the middle one, held to the neighbours; none where the three are
/// flat or bow the wrong way.
fn vertex(a: f64, b: f64, c: f64) -> f64 {
    let den = a - 2.0 * b + c;
    if den > 1.0e-12 { (0.5 * (a - c) / den).clamp(-1.0, 1.0) } else { 0.0 }
}

/// The parabola's value at that vertex: how deep a dip really is between
/// whole lags. At a high pitch a coarse period is a dozen samples, and a
/// whole lag half a sample off the period reads a poor match of a perfect
/// one.
fn floor_of(a: f64, b: f64, c: f64) -> f64 {
    let den = a - 2.0 * b + c;
    if den <= 1.0e-12 {
        return b;
    }
    // Within half a lag of the middle one, where the middle one is the
    // nearest whole lag to the floor.
    let x = (0.5 * (a - c) / den).clamp(-0.5, 0.5);
    (b + 0.5 * (c - a) * x + 0.5 * den * x * x).max(0.0)
}
