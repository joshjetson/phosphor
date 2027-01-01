//! The IR3109 four-pole low-pass, which both Junos' voices run, and the
//! wavetable synth's ladder: one filter shared, so it lives beside the
//! instruments rather than inside either.

use crate::level::tanh_approx;

/// How much of the filter's own oscillation a note starts with, and the
/// resonance above which it gets any.
///
/// The VCF on the instrument is an oscillator that does not stop: with the
/// resonance at the top of its travel it is ringing whether or not a key is
/// down, which is why a note on one of bank 7's patches — "the patches whose
/// sound sources are VCF self-oscillation", in Roland's words — is loud from
/// its first sample. A filter whose state is zeroed at the note-on has
/// nothing to ring, because the loop multiplies zero by four and gets zero,
/// so those patches came out silent.
///
/// The knee is where the four-pole loop measurably starts to sustain rather
/// than ring down: at 0.95 a kick is gone in 200 ms and at 0.9 in 50, so a
/// patch below the knee gets nothing and hears no click for it.
const SELF_OSC_KNEE: f64 = 0.9;
const SELF_OSC_SEED: f64 = 0.05;

// ── IR3109 filter ──
//
// Four one-pole sections round a feedback loop, which is the chip's own
// topology. The integrators are topology-preserving (the `g/(1+g)` form), so
// a section's pole lands on the frequency it was asked for; the naive
// `s += g*(x-s)` form it replaced sat an octave below its own coefficient and
// took the whole cascade with it. The nonlinearity is kept where the
// hardware's is — the input summer and the feedback path — rather than inside
// every integrator.
//
// The ladder is handed its integrator gain `g = tan(π f / sr)` rather than a
// cutoff, because the two instruments arrive at the frequency differently:
// the Juno-60 from a slider law a sample at a time, the Juno-106 from its
// firmware's cutoff CV once a tick.

#[derive(Debug, Clone)]
pub(crate) struct Ladder {
    s: [f64; 4],
}

impl Ladder {
    pub(crate) fn new() -> Self { Self { s: [0.0; 4] } }

    /// One sample, with the integrator gain `g` and the resonance 0..1 (four
    /// at the top, where it self-oscillates).
    #[inline]
    pub(crate) fn process(&mut self, input: f64, g: f64, resonance: f64) -> f64 {
        self.process_loop(input, g, resonance.clamp(0.0, 1.0) * 4.0, input_lift(resonance))
    }

    /// One sample with the loop's gain and the input's lift named outright:
    /// for the filter effect, whose resonance travel goes on past the Junos'
    /// four into a ring that holds at twice the rate, where the loop's
    /// half-sample delay no longer lends it the excess gain it does at one.
    #[inline]
    pub(crate) fn process_loop(&mut self, input: f64, g: f64, res: f64, compensation: f64) -> f64 {
        let gg = g / (1.0 + g);
        let fb = tanh_approx(self.s[3]);
        let mut x = tanh_approx(input * compensation - res * fb);

        for s in &mut self.s {
            let v = (x - *s) * gg;
            let y = v + *s;
            *s = y + v;
            if s.abs() < 1e-18 { *s = 0.0; }
            x = y;
        }
        // The loop is already contracting — `tanh_approx` tends to x/9 rather
        // than to 1, so four units of feedback becomes less than one unit of
        // state — but the one number that closes the loop is worth bounding
        // outright, since a self-oscillating filter has no input to bound it.
        self.s[3] = self.s[3].clamp(-4.0, 4.0);
        x
    }

    pub(crate) fn reset(&mut self) { self.s = [0.0; 4]; }

    /// Whether every stage is empty: silence in is silence out, even at the
    /// top of the resonance, since the loop has nothing to ring from. The
    /// stages flush to zero below 1e-18, so a ladder fed silence gets here.
    pub(crate) fn is_silent(&self) -> bool { self.s.iter().all(|&s| s == 0.0) }

    /// Start a note with the filter already ringing, if the resonance is far
    /// enough up its travel for the loop to keep it going. See
    /// [`SELF_OSC_SEED`].
    pub(crate) fn start(&mut self, resonance: f64) {
        let past_knee = (resonance - SELF_OSC_KNEE) / (1.0 - SELF_OSC_KNEE);
        self.s = [past_knee.clamp(0.0, 1.0) * SELF_OSC_SEED; 4];
    }
}

/// How much the input is lifted as the resonance rises, making up some of
/// the passband the loop takes away, as the chip's input compensation does.
#[inline]
pub(crate) fn input_lift(resonance: f64) -> f64 {
    1.0 + resonance * 0.5
}

/// The ladder's small-signal response at `hz`, in decibels, for a corner at
/// `corner_hz` and a resonance of 0..1: what a picture of either Junos'
/// filter draws. The corner is clamped where the voice clamps it.
#[must_use]
pub(crate) fn response_db(hz: f64, corner_hz: f64, resonance: f64, sr: f64) -> f64 {
    let resonance = resonance.clamp(0.0, 1.0);
    crate::synth::ladder_db(hz, corner_hz.min(sr * 0.45), resonance * 4.0, sr) + 20.0 * input_lift(resonance).log10()
}

/// The integrator gain for a corner at `hz`, clamped where both instruments
/// clamp it: just short of Nyquist, past which the prewarp runs away.
#[inline]
pub(crate) fn gain_for(hz: f64, sr: f64) -> f64 {
    let freq = hz.min(sr * 0.45);
    (std::f64::consts::PI * freq / sr).tan()
}

/// The corner to ask the ladder for so that it rings at `hz` when it
/// self-oscillates.
///
/// The loop is closed through the last stage's trapezoidal state, which
/// stands half a sample ahead of its output, so the loop carries half a
/// sample of delay the analog one does not. Four poles turn that into a
/// pitch error of about −(π/2)·hz/sr: a ladder ringing at 992 Hz at 48 kHz
/// came out 3% flat, half a semitone. Raising the corner by the same
/// fraction, in proportion to the resonance, cancels it where the ring is
/// the note and leaves the corner alone where there is no ring.
#[inline]
pub(crate) fn ringing_at(hz: f64, resonance: f64, sr: f64) -> f64 {
    hz * (1.0 + std::f64::consts::FRAC_PI_2 * hz / sr * resonance.clamp(0.0, 1.0))
}
