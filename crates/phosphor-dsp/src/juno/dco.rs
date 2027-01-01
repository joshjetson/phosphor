//! The DCO: one ramp per voice, its pulse comparator and its sub flip-flop,
//! and the mixer that follows them.

use crate::blep::poly_blep;
use crate::osc_picture::{noise, pulse_words, OscPicture, RATE};

// ── DCO ──
//
// One ramp per voice, reset by the divider. On a Juno-6/60 the reset is a PNP
// transistor fired on the falling edge of the clock and the integrator charges
// positive, so the ramp is a *falling* sawtooth; on a Juno-106 the integrator
// runs the other way and the sawtooth *rises*. Either way the pulse is a
// comparator on that same ramp, so it is phase-locked to it and its edge lands
// wherever the threshold crosses; the sub is a D-type flip-flop on the clock,
// so it is exactly half the frequency and in phase with the reset.

/// Which way the ramp runs between resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Polarity {
    /// The Juno-6 and Juno-60: 1 down to −1 across the period.
    Falling,
    /// The Juno-106: −1 up to 1.
    Rising,
}

/// The phase step a sample for `freq`, held between 0.1 Hz and just short
/// of Nyquist.
#[inline]
fn step_for(freq: f64, sr: f64) -> f64 {
    freq.clamp(0.1, sr * 0.45) / sr
}

#[derive(Debug, Clone)]
pub(super) struct JunoDco {
    phase: f64,
    sub_phase: bool, // flip-flop for sub-oscillator
    dt: f64,
    /// The step the counter takes up at its next reset. The 106's divider is
    /// only reloaded at the start of a cycle, so a new pitch lands there;
    /// [`Self::set_freq`] takes it at once and keeps the two the same,
    /// [`Self::reload_at_reset`] leaves it waiting for the reset.
    next_dt: f64,
    polarity: Polarity,
}

impl JunoDco {
    pub(super) fn new() -> Self {
        Self { phase: 0.0, sub_phase: false, dt: 0.01, next_dt: 0.01, polarity: Polarity::Falling }
    }

    /// The same DCO with its ramp running the other way.
    pub(super) fn with_polarity(self, polarity: Polarity) -> Self {
        Self { polarity, ..self }
    }

    /// The DCO for voice `voice` of six, its ramp started where that voice's
    /// own counter might be.
    ///
    /// On the instrument each voice's counter has run free since power-on,
    /// so no two are in step. Six ramps started together sum as one, and
    /// unison is one voice six times as loud; six at random phases sum, on
    /// average, to √6 of a voice in every harmonic. These six are a fixed
    /// draw that does just that — each of the first eight harmonics sums to
    /// between 1.7 and 3.0 — so every render is the same. An even spread
    /// round the cycle would not do: the golden-ratio steps tried first left
    /// the fundamental at 0.85 of one voice.
    pub(super) fn for_voice(voice: usize) -> Self {
        const START: [f64; 6] = [0.0, 0.9278, 0.3012, 0.9168, 0.1435, 0.478];
        Self { phase: START[voice % START.len()], ..Self::new() }
    }

    pub(super) fn set_freq(&mut self, freq: f64, sr: f64) {
        self.dt = step_for(freq, sr);
        self.next_dt = self.dt;
    }

    /// A new pitch taken up only at the next reset, as the Juno-106's
    /// counters take a new divide ratio.
    pub(super) fn reload_at_reset(&mut self, freq: f64, sr: f64) {
        self.next_dt = step_for(freq, sr);
    }

    /// Returns (saw, pulse, sub_osc).
    pub(super) fn tick(&mut self, pulse_width: f64) -> (f64, f64, f64) {
        let dt = self.dt;
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.sub_phase = !self.sub_phase; // divide by 2
            self.dt = self.next_dt;
        }
        let t = self.phase;

        // Sawtooth: falling, 1 down to -1 across the period, or the same
        // turned over. A branch on the switch rather than a multiply by ±1,
        // so the falling ramp is the expression it always was.
        let falling = 1.0 - 2.0 * t + poly_blep(t, dt);
        let saw = match self.polarity {
            Polarity::Falling => falling,
            Polarity::Rising => -falling,
        };

        // Pulse: the comparator threshold on the same ramp, through the
        // capacitor that couples the waveforms into the filter. A pulse
        // narrowed from half its period sits off centre by 2·pw − 1, and
        // the Junos' PWM only ever narrows it, so uncoupled that offset
        // went through the filter and the VCA as a thump shaped like the
        // envelope and on out of the instrument as a DC level larger than
        // the note (E: per-voice coupling after the DCO, as the clones
        // measure it). The capacitor is taken as settled, its offset
        // subtracted outright: a voice that starts from rest then has no
        // charging transient, and nothing below the audio band is left.
        let pw = pulse_width.clamp(0.05, 0.95);
        let mut pulse = if t < pw { 1.0 } else { -1.0 };
        pulse += poly_blep(t, dt);
        pulse -= poly_blep((t - pw).rem_euclid(1.0), dt);
        pulse -= 2.0 * pw - 1.0;

        // Sub-oscillator: square wave, one octave down
        let sub = if self.sub_phase { 1.0 } else { -1.0 };

        (saw, pulse, sub)
    }
}

// ── Mixer ──

/// The DCO mixer: two switches and two faders, the same four on both
/// instruments.
#[derive(Debug, Clone, Copy)]
pub(super) struct MixLevels {
    pub(super) saw: bool,
    pub(super) pulse: bool,
    pub(super) sub: f64,
    pub(super) noise: f64,
}

impl MixLevels {
    /// One sample of the mix, from the DCO's `(saw, pulse, sub)` and the
    /// shared noise.
    #[inline]
    pub(super) fn mix(&self, (saw, pulse, sub): (f64, f64, f64), noise: f64) -> f64 {
        let mut mixed = 0.0;
        let mut weight = 0.0;
        if self.saw { mixed += saw; weight += 1.0; }
        if self.pulse { mixed += pulse; weight += 1.0; }
        mixed += sub * self.sub;
        weight += self.sub;
        mixed += noise * self.noise;
        weight += self.noise;
        // Scale so that adding a source raises the level rather than the peak.
        if weight > 1.0 { mixed /= weight.sqrt(); }
        mixed
    }
}

// ── Picture ──

/// The DCO and its mixer played for a picture (see [`crate::osc_picture`]):
/// the ramp running `polarity`'s way, the pulse at `width`, the sub's
/// flip-flop, and the picture's own steady noise at the noise fader's level.
/// `moved` names what sweeps the width, when something does: the picture
/// then shows the far end of the sweep, and its words say so.
pub(super) fn picture(levels: MixLevels, width: f64, polarity: Polarity, moved: Option<&str>) -> OscPicture {
    let mut parts: Vec<String> = Vec::new();
    if levels.saw {
        parts.push("saw".into());
    }
    if levels.pulse {
        let pulse = pulse_words(width.clamp(0.05, 0.95));
        parts.push(moved.map_or_else(|| pulse.clone(), |by| format!("{pulse} {by}")));
    }
    if levels.sub > 0.0 {
        parts.push("sub".into());
    }
    if levels.noise > 0.0 {
        parts.push("noise".into());
    }
    let heard = !parts.is_empty();
    let words = if heard { parts.join("+") } else { "off".into() };
    let mut dco = JunoDco::new().with_polarity(polarity);
    dco.set_freq(1.0, RATE);
    let mut i = 0;
    let tick = move || {
        i += 1;
        levels.mix(dco.tick(width), noise(i))
    };
    OscPicture::play(tick, words, heard, false)
}
