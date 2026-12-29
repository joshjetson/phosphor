//! The two banks, and what moves them: the band controls' glide, the
//! crossfade from one band count to another, and the idle path.

use super::bands::BandSet;
use super::params::{bands_of, is_on, MAX_BANDS, PARAM_EVEN, PARAM_FORMANT, PARAM_HIGH_HZ, PARAM_HOLD, PARAM_LOW_HZ, PARAM_SPREAD, PARAM_WIDTH};

/// How long a change of band count crosses from one bank to the other.
const FADE_S: f64 = 0.020;

/// The glide on the controls that move the bands.
const GLIDE_S: f64 = 0.030;

/// Below this a band's level is nothing: −120 dB.
const IDLE_LEVEL: f32 = 1.0e-6;

/// Below this a memory is zero.
pub(super) const FLUSH: f32 = 1.0e-20;

/// Control steps between flushes: about 20 ms at 48 kHz.
const FLUSH_EVERY: usize = 32;

/// The controls that move the bands, as they glide: low and high as log2
/// hertz, so a sweep moves evenly in pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BandControls {
    low: f64,
    high: f64,
    width: f64,
    formant: f64,
    spread: f64,
    even: f64,
}

impl BandControls {
    fn of(p: &[f32]) -> Self {
        Self {
            low: f64::from(p[PARAM_LOW_HZ]).log2(),
            high: f64::from(p[PARAM_HIGH_HZ]).log2(),
            width: f64::from(p[PARAM_WIDTH]),
            formant: f64::from(p[PARAM_FORMANT]),
            spread: f64::from(p[PARAM_SPREAD]) / 100.0,
            even: f64::from(p[PARAM_EVEN]) / 100.0,
        }
    }

    /// A step of the glide towards `to`, landing on it once within a
    /// millionth, so nothing is redesigned for the rest of the glide.
    fn glide(&mut self, to: Self, a: f64) {
        for (value, target) in [
            (&mut self.low, to.low),
            (&mut self.high, to.high),
            (&mut self.width, to.width),
            (&mut self.formant, to.formant),
            (&mut self.spread, to.spread),
            (&mut self.even, to.even),
        ] {
            *value += a * (target - *value);
            if (*value - target).abs() < 1.0e-6 {
                *value = target;
            }
        }
    }

    /// As the bank takes them: (low, high, width) and (shift, spread).
    fn settings(self) -> ((f64, f64, f64), (f64, f64)) {
        ((self.low.exp2(), self.high.exp2(), self.width), (self.formant, self.spread))
    }
}

/// The band sets' level readings for the panel.
pub(super) struct BandReadings {
    pub(super) bands: usize,
    pub(super) level: [f32; MAX_BANDS],
    pub(super) carrier: [f32; MAX_BANDS],
    pub(super) holding: bool,
    pub(super) held_nothing: bool,
}

/// The two banks.
pub(super) struct Banks {
    sets: [BandSet; 2],
    active: usize,
    /// How far a crossfade to the other bank has gone, while one runs.
    fade: Option<f32>,
    fade_step: f32,
    controls: BandControls,
    glide: f64,
    hold_step: f32,
    /// Samples a control step.
    step: usize,
    until_flush: usize,
    pub(super) idle: bool,
    sample_rate: f64,
}

impl Banks {
    pub(super) fn new(fs: f64, step: usize) -> Self {
        Self {
            sets: [BandSet::new(fs), BandSet::new(fs)],
            active: 0,
            fade: None,
            fade_step: (1.0 / (FADE_S * fs)) as f32,
            controls: BandControls { low: 0.0, high: 0.0, width: 1.2, formant: 0.0, spread: 0.0, even: 0.0 },
            glide: 1.0 - (-(step as f64) / (GLIDE_S * fs)).exp(),
            hold_step: (1.0 / (super::follow::HOLD_FADE_S * fs)) as f32,
            step,
            until_flush: FLUSH_EVERY,
            idle: false,
            sample_rate: fs,
        }
    }

    /// Every control landed and the bank in use built for them, from rest.
    pub(super) fn snap(&mut self, p: &[f32]) {
        self.controls = BandControls::of(p);
        let (bands, shape) = self.controls.settings();
        self.sets[self.active].configure(bands_of(p), bands, shape, self.sample_rate);
        self.fade = None;
    }

    pub(super) fn reset(&mut self) {
        for set in &mut self.sets {
            set.reset();
        }
        self.idle = false;
        self.until_flush = FLUSH_EVERY;
    }

    /// The banks running: the one in use, and the one being faded to.
    fn live(&self) -> impl Iterator<Item = usize> {
        [Some(self.active), self.fade.map(|_| 1 - self.active)].into_iter().flatten()
    }

    /// The bank the sound is heading to.
    fn heading(&self) -> usize {
        if self.fade.is_some() { 1 - self.active } else { self.active }
    }

    /// Once a control step: the controls glide, a new band count starts its
    /// crossfade, the banks retune, the memories are flushed and the idle
    /// path is decided — idle when the voice gate is `shut`, nothing is
    /// held and every level is under −120 dB. Answers where the bank
    /// heading out tops out, for the sibilance pass, and whether this step
    /// flushed — so the rest of the vocoder flushes with it.
    pub(super) fn step(&mut self, p: &[f32], shut: bool) -> (f64, bool) {
        let fs = self.sample_rate;
        self.controls.glide(BandControls::of(p), self.glide);
        let (bands, shape) = self.controls.settings();
        let wanted = bands_of(p);
        if self.fade.is_none() && wanted != self.sets[self.active].bands() {
            self.sets[1 - self.active].configure(wanted, bands, shape, fs);
            self.fade = Some(0.0);
        }
        let even = self.controls.even as f32;
        // The memories are flushed every [`FLUSH_EVERY`] steps: a memory
        // takes far longer than that to decay into subnormal numbers.
        self.until_flush = self.until_flush.saturating_sub(1);
        let flush = self.until_flush == 0;
        if flush {
            self.until_flush = FLUSH_EVERY;
        }
        let live: [Option<usize>; 2] = [Some(self.active), self.fade.map(|_| 1 - self.active)];
        for s in live.into_iter().flatten() {
            let set = &mut self.sets[s];
            set.retune(bands, shape, fs);
            set.plan_even(even, self.step);
            if flush {
                set.flush_below(FLUSH);
            }
        }
        let quiet = shut
            && !is_on(p, PARAM_HOLD)
            && self.fade.is_none()
            && self.live().all(|s| self.sets[s].quiet(IDLE_LEVEL) && !self.sets[s].holding().0);
        // Into idle: everything to exact rest, to start again from silence.
        if quiet && !self.idle {
            for set in &mut self.sets {
                set.reset();
            }
            self.idle = true;
        }
        (self.sets[self.heading()].layout().top(), flush)
    }

    /// One sample: the voice's and the carrier's quadrature pairs through
    /// the bank in use — and through the other while a crossfade runs — the
    /// left and right out.
    #[inline]
    pub(super) fn tick(&mut self, voice: (f32, f32), carrier: (f32, f32), gate: f32, times: (f32, f32), hold: bool) -> (f32, f32) {
        let hold = (hold, self.hold_step);
        // Idle until the gate opens: then at once, on that sample, so not
        // a moment of the first syllable is missed.
        if self.idle {
            if gate == 0.0 && !hold.0 {
                return (0.0, 0.0);
            }
            self.idle = false;
        }
        let Some(position) = self.fade else {
            let set = &mut self.sets[self.active];
            set.analyse(voice, gate, times, hold);
            return set.synthesise(carrier);
        };
        let (from, to) = (self.active, 1 - self.active);
        let (mut left, mut right) = (0.0, 0.0);
        for (s, w) in [(from, 1.0 - position), (to, position)] {
            self.sets[s].analyse(voice, gate, times, hold);
            let (l, r) = self.sets[s].synthesise(carrier);
            left += w * l;
            right += w * r;
        }
        let position = position + self.fade_step;
        if position >= 1.0 {
            self.sets[from].reset();
            self.active = to;
            self.fade = None;
        } else {
            self.fade = Some(position);
        }
        (left, right)
    }

    /// The bank heading out's levels since the last read, its carrier's
    /// levels, and its hold.
    pub(super) fn readings(&mut self) -> BandReadings {
        let set = &mut self.sets[if self.fade.is_some() { 1 - self.active } else { self.active }];
        let mut level = [0.0; MAX_BANDS];
        set.take_peaks(&mut level);
        let (holding, held_nothing) = set.holding();
        BandReadings { bands: set.bands(), level, carrier: *set.even.carrier(), holding, held_nothing }
    }

    /// Whether every synthesis memory is exactly at rest.
    #[cfg(test)]
    pub(super) fn synthesis_silent(&self) -> bool {
        self.sets.iter().all(BandSet::synthesis_silent)
    }
}
