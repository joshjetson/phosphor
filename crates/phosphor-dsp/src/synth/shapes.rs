//! The synth's envelope and ladder filter as closed forms, for drawing.
//!
//! A panel that draws an envelope or a filter curve should draw the one the
//! voice runs, not a textbook sketch of one. These are the same arithmetic
//! as [`super::Envelope`] and [`super::Ladder`], solved for a time or a
//! frequency instead of stepped a sample at a time, and the tests below hold
//! each one against the running code. Pure functions: nothing here touches
//! a voice or the audio thread.
//!
//! The other instruments draw through the same two shapes. Their envelopes
//! are the same capacitor charging toward a target — the constants are each
//! one's own, which is what [`EnvCurve`] carries — and their low-passes that
//! are ladders are the same four stages round a loop, which is what
//! [`ladder_db`] solves; each instrument's own picture helpers sit beside its
//! voice, tested against it there.

use super::{ATTACK_AIM, ENV_CONSTANTS, ENV_UNDERSHOOT, LADDER_RES_MAX};

/// How an envelope's segments bend: the attack as its [`Attack`] says, the
/// decay and the release each as its [`Fall`] says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvCurve {
    pub attack: Attack,
    pub decay: Fall,
    pub release: Fall,
}

/// How an attack climbs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Attack {
    /// A capacitor charging toward `aim`, past 1.0, stopping at 1.0 after
    /// `constants` time constants.
    Charge { aim: f64, constants: f64 },
    /// A digital envelope's: a fixed step at a time, a straight line.
    Linear,
}

/// A falling segment: it aims `undershoot` of its distance past its target
/// and arrives after `constants` time constants. A capacitor charging past
/// its target and a digital multiply that loses a fixed amount a step are
/// both this curve; for an exponential that lands on its target the two are
/// tied, `constants = ln(1 + 1/undershoot)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    pub constants: f64,
    pub undershoot: f64,
}

/// The curve this synth's envelopes run, and the Juno-60's, Jupiter's,
/// Odyssey's, Little Phatty's and Prophet-6's: the measured Juno-60 one.
pub const RC_CURVE: EnvCurve = EnvCurve {
    attack: Attack::Charge { aim: ATTACK_AIM, constants: 1.0 },
    decay: RC_FALL,
    release: RC_FALL,
};

const RC_FALL: Fall = Fall { constants: ENV_CONSTANTS, undershoot: ENV_UNDERSHOOT };

/// An envelope's settings: a delay before the attack and a hold at the top
/// of it (most have neither), three times in seconds and a sustain level,
/// and the curve its segments take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvShape {
    pub delay: f64,
    pub attack: f64,
    pub hold: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
    pub curve: EnvCurve,
}

/// Which panel control is behind each part of an instrument's pictures, by
/// its place in the panel: the knob that moves the filter's drawn corner,
/// the one that lifts its peak, and each envelope's attack, decay, sustain
/// and release, in that order. A part with no one plain control behind it —
/// an AR envelope's decay, a level worked out from two levers, an envelope
/// a switch has swapped for a fixed gate — is `None`, so a handle on it has
/// nothing to turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureControls {
    pub cutoff: Option<usize>,
    pub resonance: Option<usize>,
    pub filter_env: [Option<usize>; 4],
    pub amp_env: [Option<usize>; 4],
}

impl PictureControls {
    /// An envelope's four sliders, attack to release, each a control.
    #[must_use]
    pub const fn adsr([a, d, s, r]: [usize; 4]) -> [Option<usize>; 4] {
        [Some(a), Some(d), Some(s), Some(r)]
    }
}

impl EnvShape {
    /// Four settings on the common curve, with no delay and no hold.
    #[must_use]
    pub fn new(attack: f64, decay: f64, sustain: f64, release: f64) -> Self {
        Self { delay: 0.0, attack, hold: 0.0, decay, sustain, release, curve: RC_CURVE }
    }

    /// The shape four panel sliders (attack, decay, sustain, release, each
    /// 0..1) give, through the instrument's own tapers.
    #[must_use]
    pub fn from_sliders(sliders: [f32; 4]) -> Self {
        let t = super::env_times(sliders);
        Self::new(t.attack, t.decay, t.sustain, t.release)
    }

    /// How long the drawing's timed stretches take: the delay, attack, hold
    /// and decay, and the release — what a picture scales its time axis by.
    #[must_use]
    pub fn timed(&self) -> f64 {
        self.held_for() + self.release
    }

    /// How long the key-down stretches before the sustain take: the delay,
    /// the attack, the hold and the decay.
    #[must_use]
    pub fn held_for(&self) -> f64 {
        self.delay + self.attack + self.hold + self.decay
    }

    /// The level `t` seconds after the key went down, for a key held
    /// `gate` seconds. Each segment is the one-pole charge the voice runs:
    /// the attack aims past 1.0 and stops there after its time constants;
    /// decay and release aim a little past their targets and arrive after
    /// theirs, so the slider's time is the segment's.
    #[must_use]
    pub fn level(&self, gate: f64, t: f64) -> f64 {
        if t < 0.0 {
            return 0.0;
        }
        if t <= gate {
            return self.held(t);
        }
        let from = self.held(gate);
        let since = t - gate;
        if self.release <= 0.0 || since >= self.release {
            return 0.0;
        }
        let fall = &self.curve.release;
        let aim = -fall.undershoot * from;
        (aim + (from - aim) * (-fall.constants * since / self.release).exp()).max(0.0)
    }

    /// The level while the key is held.
    fn held(&self, t: f64) -> f64 {
        let c = &self.curve;
        let t = t - self.delay;
        if t < 0.0 {
            return 0.0;
        }
        if t < self.attack {
            return match c.attack {
                Attack::Charge { aim, constants } => (aim * (1.0 - (-constants * t / self.attack).exp())).min(1.0),
                Attack::Linear => t / self.attack,
            };
        }
        let since = t - self.attack - self.hold;
        if since < 0.0 {
            return 1.0;
        }
        let s = self.sustain;
        if s >= 1.0 {
            return 1.0;
        }
        if self.decay <= 0.0 || since >= self.decay {
            // A sustain of zero ends the note at the bottom of the decay.
            return s.max(0.0);
        }
        let aim = s - c.decay.undershoot * (1.0 - s);
        (aim + (1.0 - aim) * (-c.decay.constants * since / self.decay).exp()).max(s)
    }
}

/// The ladder's small-signal response at `hz`, in decibels, for a corner at
/// `corner_hz` and a resonance of 0..1, at the sample rate it runs at.
///
/// The exact linear response of the four topology-preserving one-poles and
/// the loop round them, the loop closed through the last stage's state as
/// the voice closes it — so the bass loss that comes up with the resonance
/// and the bilinear pull to zero at Nyquist are both in the picture. The
/// saturators are left out: they are unity for a signal small enough to
/// draw a response from.
#[must_use]
pub fn ladder_response_db(hz: f64, corner_hz: f64, resonance: f64, sample_rate: f64) -> f64 {
    ladder_db(hz, corner_hz.min(sample_rate * 0.49), resonance.clamp(0.0, 1.0) * LADDER_RES_MAX, sample_rate)
}

/// Any four-stage ladder of these one-poles with its loop closed through
/// the last stage's state, `k` the loop gain (resonance times the
/// instrument's own maximum), the corner already where the voice clamps it.
#[must_use]
pub fn ladder_db(hz: f64, corner_hz: f64, k: f64, sample_rate: f64) -> f64 {
    power_db(ladder_tap(unit_z(hz, sample_rate), stage_gain(corner_hz, sample_rate), k, 4))
}

/// A response at one frequency: real and imaginary parts.
pub(crate) type Complex = (f64, f64);

/// The point on the unit circle a frequency is at.
pub(crate) fn unit_z(hz: f64, sample_rate: f64) -> Complex {
    let w = std::f64::consts::TAU * hz / sample_rate;
    (w.cos(), w.sin())
}

/// The ladder's linear response at `z`, read at section `poles` (1 to 4)
/// with the loop always closed round all four — how a ladder with a pole
/// switch taps it. `gg` is a stage's `g / (1 + g)`. Each section passes
/// gg (z + 1) / (z − p) of its input, and the loop reads the last
/// section's state, 2 gg / (z − p) of that section's input, at the top of
/// the sample.
pub(crate) fn ladder_tap(z: Complex, gg: f64, k: f64, poles: usize) -> Complex {
    let pole = (z.0 - (1.0 - 2.0 * gg), z.1);
    let stage = c_div((gg * (z.0 + 1.0), gg * z.1), pole);
    let state = c_div((2.0 * gg, 0.0), pole);
    let around = c_mul(state, c_mul(c_mul(stage, stage), stage));
    let tap = (1..poles).fold(stage, |h, _| c_mul(h, stage));
    c_div(tap, (1.0 + k * around.0, k * around.1))
}

/// A single topology-preserving one-pole at `corner_hz`: its low-pass
/// output, or — `high` — what the input minus that leaves, which is how
/// every one-pole high-pass in the box is built.
#[must_use]
pub fn one_pole_db(hz: f64, corner_hz: f64, high: bool, sample_rate: f64) -> f64 {
    let (lp, _) = one_pole(hz, stage_gain(corner_hz, sample_rate), sample_rate);
    power_db(if high { (1.0 - lp.0, -lp.1) } else { lp })
}

/// A first-order shelf built on the same one-pole, split at `pole_hz`:
/// `hf_db` at the top and `hf_db` plus `zero_hz / pole_hz` at the bottom,
/// `hf · (high + zero/pole · low)`.
#[must_use]
pub fn shelf_db(hz: f64, pole_hz: f64, zero_hz: f64, hf_db: f64, sample_rate: f64) -> f64 {
    let (lp, _) = one_pole(hz, stage_gain(pole_hz, sample_rate), sample_rate);
    let lift = zero_hz / pole_hz;
    power_db((1.0 - lp.0 + lift * lp.0, -lp.1 + lift * lp.1)) + hf_db
}

/// A two-pole state-variable filter's response at `hz`, in decibels, its
/// three outputs mixed `(low, band, high)`, `g` the prewarped corner
/// (`tan(π·corner/fs)`, after whatever clamp the voice puts on the corner)
/// and `damping` its 1/Q.
///
/// Exact rather than a textbook curve: the filter's integrators are
/// trapezoidal, which is the bilinear transform, so on the unit circle its
/// `s` is `j·tan(πf/fs)/g` and the three outputs are the analog SVF's `1`,
/// `s` and `s²` over `s² + s/Q + 1` at that frequency — the warp toward
/// Nyquist included. Every instrument with a state-variable filter draws it
/// through here.
#[must_use]
pub fn svf_db(hz: f64, g: f64, damping: f64, mix: (f64, f64, f64), sample_rate: f64) -> f64 {
    let (real, imag, below, w) = svf_terms(hz, g, mix, sample_rate);
    // |low − high·w² + j·band·w|² over |1 − w² + j·w/Q|².
    let power = (real * real + imag * imag) / (below * below + damping * damping * w * w);
    10.0 * power.max(1e-30).log10()
}

/// The same filter's response as a complex number: for sections run side
/// by side, whose responses add before their level is taken.
#[must_use]
pub fn svf_response(hz: f64, g: f64, damping: f64, mix: (f64, f64, f64), sample_rate: f64) -> Complex {
    let (real, imag, below, w) = svf_terms(hz, g, mix, sample_rate);
    c_div((real, imag), (below, damping * w))
}

/// The response's parts at `hz`: the numerator's real and imaginary parts,
/// the denominator's real part, and the warped frequency.
fn svf_terms(hz: f64, g: f64, (low, band, high): (f64, f64, f64), sample_rate: f64) -> (f64, f64, f64, f64) {
    let w = (std::f64::consts::PI * hz / sample_rate).tan() / g;
    (low - high * w * w, band * w, 1.0 - w * w, w)
}

/// `g / (1 + g)` for the prewarped corner.
fn stage_gain(corner_hz: f64, sample_rate: f64) -> f64 {
    let g = (std::f64::consts::PI * corner_hz / sample_rate).tan();
    g / (1.0 + g)
}

/// One stage's response, gg (z + 1) / (z − p), at `hz`; and z.
fn one_pole(hz: f64, gg: f64, sample_rate: f64) -> (Complex, Complex) {
    let z = unit_z(hz, sample_rate);
    let pole = (z.0 - (1.0 - 2.0 * gg), z.1);
    (c_div((gg * (z.0 + 1.0), gg * z.1), pole), z)
}

/// The shapes the instruments' LFOs run, as a picture needs them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Triangle,
    Sine,
    /// Rising from the bottom of the cycle to the top.
    SawUp,
    SawDown,
    Square,
    /// A new level each cycle. A random source has no one shape, so the
    /// picture draws steps of a fixed sequence — the kind of thing it does,
    /// not the levels it will pick.
    SampleHold,
}

impl Wave {
    /// The level, −1..1, at `phase` (0..1) of cycle number `cycle`, in the
    /// phase convention the running LFOs share: a triangle starts at the
    /// bottom, a square starts high.
    #[must_use]
    pub fn at(self, phase: f64, cycle: i64) -> f64 {
        let t = phase.rem_euclid(1.0);
        match self {
            Self::Triangle => {
                if t < 0.5 {
                    4.0 * t - 1.0
                } else {
                    3.0 - 4.0 * t
                }
            }
            Self::Sine => (std::f64::consts::TAU * t).sin(),
            Self::SawUp => 2.0 * t - 1.0,
            Self::SawDown => 1.0 - 2.0 * t,
            Self::Square => {
                if t < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Self::SampleHold => {
                // A fixed, well-spread walk: golden-ratio steps round the
                // unit interval.
                let x = (cycle as f64 * 0.618_033_988_75).rem_euclid(1.0);
                2.0 * x - 1.0
            }
        }
    }
}

/// An instrument LFO as its panel draws it: the shape, the rate, a delay —
/// silence for `hold` seconds, then a fade in over `fade` — where in its
/// cycle a key-down starts it, and which way up it sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LfoPicture {
    pub wave: Wave,
    pub hz: f64,
    pub hold: f64,
    pub fade: f64,
    /// The cycle a key-down starts it at, 0..1.
    pub phase: f64,
    /// Swinging 0..1 above its centre line rather than −1..1 either side of
    /// it — how some instruments run their saws and squares, so a trill on
    /// pitch goes up from the note.
    pub unipolar: bool,
}

impl LfoPicture {
    /// A free-running LFO with no delay.
    #[must_use]
    pub fn free(wave: Wave, hz: f64) -> Self {
        Self::delayed(wave, hz, 0.0, 0.0)
    }

    /// An LFO held silent for `hold` seconds after a key, then faded in over
    /// `fade`.
    #[must_use]
    pub fn delayed(wave: Wave, hz: f64, hold: f64, fade: f64) -> Self {
        Self { wave, hz, hold, fade, phase: 0.0, unipolar: false }
    }

    /// The same, starting `phase` of a cycle in.
    #[must_use]
    pub fn starting_at(self, phase: f64) -> Self {
        Self { phase, ..self }
    }

    /// The same, swinging 0..1.
    #[must_use]
    pub fn unipolar(self) -> Self {
        Self { unipolar: true, ..self }
    }

    /// The level `t` seconds after a key went down: the wave times the
    /// delay's ramp, −1..1 (0..1 when unipolar).
    #[must_use]
    pub fn level(&self, t: f64) -> f64 {
        let ramp = if t < self.hold {
            0.0
        } else if self.fade <= 0.0 {
            1.0
        } else {
            ((t - self.hold) / self.fade).min(1.0)
        };
        let at = t * self.hz + self.phase;
        let wave = self.wave.at(at.fract(), at.floor() as i64);
        if self.unipolar { (0.5 + 0.5 * wave) * ramp } else { wave * ramp }
    }
}

/// A response's level, in decibels.
pub(crate) fn power_db(h: Complex) -> f64 {
    10.0 * (h.0 * h.0 + h.1 * h.1).max(1e-30).log10()
}

// ── The panel's pictures ──
//
// Every instrument with pictures answers these six, under the same names,
// from its own panel values: the dispatcher in the front end reads them by
// instrument, and a new instrument joins by writing the six. The sixth,
// `picture_controls`, names the controls behind the others, so a handle
// dragged on a picture turns the same control the keys do.

/// Envelope 2, which the filter's `vcf env` sweeps.
#[must_use]
pub fn filter_env(params: &[f32]) -> EnvShape {
    use super::{P_ATTACK2, P_DECAY2, P_RELEASE2, P_SUSTAIN2};
    EnvShape::from_sliders(sliders(params, [P_ATTACK2, P_DECAY2, P_SUSTAIN2, P_RELEASE2]))
}

/// Envelope 1, which shapes the amplifier.
#[must_use]
pub fn amp_env(params: &[f32]) -> EnvShape {
    use super::{P_ATTACK1, P_DECAY1, P_RELEASE1, P_SUSTAIN1};
    EnvShape::from_sliders(sliders(params, [P_ATTACK1, P_DECAY1, P_SUSTAIN1, P_RELEASE1]))
}

/// Where the cutoff knob puts the corner, for a note at middle C (where the
/// keyboard follow adds nothing) with the envelope at rest.
#[must_use]
pub fn filter_corner_hz(params: &[f32]) -> f64 {
    super::cutoff_hz(knob(params, super::P_CUTOFF))
}

/// The low-pass's response at `hz` with the panel's cutoff and resonance.
#[must_use]
pub fn filter_db(params: &[f32], hz: f64, sample_rate: f64) -> f64 {
    ladder_response_db(hz, filter_corner_hz(params), knob(params, super::P_RESO), sample_rate)
}

/// The controls behind the four above.
#[must_use]
pub fn picture_controls(_params: &[f32]) -> PictureControls {
    use super::{P_ATTACK1, P_ATTACK2, P_DECAY1, P_DECAY2, P_RELEASE1, P_RELEASE2, P_SUSTAIN1, P_SUSTAIN2};
    PictureControls {
        cutoff: Some(super::P_CUTOFF),
        resonance: Some(super::P_RESO),
        filter_env: PictureControls::adsr([P_ATTACK2, P_DECAY2, P_SUSTAIN2, P_RELEASE2]),
        amp_env: PictureControls::adsr([P_ATTACK1, P_DECAY1, P_SUSTAIN1, P_RELEASE1]),
    }
}

/// LFO 1, free-running.
#[must_use]
pub fn lfo_picture(params: &[f32]) -> LfoPicture {
    use super::{LfoShape, LFO_SHAPE_COUNT, P_LFO1_RATE, P_LFO1_WAVE};
    let shape = LfoShape::from_index(super::selector(params.get(P_LFO1_WAVE).copied().unwrap_or(0.0), LFO_SHAPE_COUNT));
    let wave = match shape {
        LfoShape::Triangle => Wave::Triangle,
        LfoShape::Sine => Wave::Sine,
        LfoShape::Saw => Wave::SawUp,
        LfoShape::Square => Wave::Square,
        LfoShape::SampleHold => Wave::SampleHold,
    };
    LfoPicture::free(wave, super::lfo_hz(knob(params, P_LFO1_RATE)))
}

/// One panel value, 0 where the block is short.
fn knob(params: &[f32], index: usize) -> f64 {
    f64::from(params.get(index).copied().unwrap_or(0.0))
}

fn sliders(params: &[f32], at: [usize; 4]) -> [f32; 4] {
    at.map(|i| params.get(i).copied().unwrap_or(0.0))
}

pub(crate) fn c_mul(a: Complex, b: Complex) -> Complex {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

pub(crate) fn c_div(a: Complex, b: Complex) -> Complex {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

#[cfg(test)]
mod tests {
    use super::super::{EnvTimes, Envelope, Ladder};
    use super::*;

    /// Each drawn LFO shape against the running LFO's, sample by sample,
    /// passing over the instants a square jumps.
    #[test]
    fn the_drawn_lfo_is_the_running_lfo() {
        use super::super::{Lfo, LfoShape};
        let (sr, rate) = (1_000.0, 3.0);
        for (shape, wave) in [
            (LfoShape::Triangle, Wave::Triangle),
            (LfoShape::Sine, Wave::Sine),
            (LfoShape::Saw, Wave::SawUp),
            (LfoShape::Square, Wave::Square),
        ] {
            let mut lfo = Lfo::new(1);
            let picture = LfoPicture::free(wave, rate);
            for i in 0..2_000 {
                let running = lfo.tick(shape, rate, sr);
                let t = (i + 1) as f64 / sr;
                let phase = (t * rate).fract();
                if phase < 1e-6 || (phase - 0.5).abs() < 1e-6 || phase > 1.0 - 1e-6 {
                    continue;
                }
                assert!((running - picture.level(t)).abs() < 1e-6, "{wave:?} sample {i}");
            }
        }
    }

    /// The closed form against the envelope the voice runs, sample by
    /// sample, through a key held and let go mid-decay and one let go
    /// mid-attack.
    #[test]
    fn the_drawn_envelope_is_the_running_envelope() {
        let sr = 48_000.0;
        for (shape, gate) in [
            (EnvShape::new(0.05, 0.3, 0.6, 0.4), 0.2),
            (EnvShape::new(0.2, 0.1, 0.3, 0.25), 0.1),
            (EnvShape::new(0.01, 0.2, 0.0, 0.1), 0.5),
        ] {
            let mut env = Envelope::new(sr);
            env.set_times(EnvTimes { attack: shape.attack, decay: shape.decay, sustain: shape.sustain, release: shape.release });
            env.trigger();
            let n = ((gate + shape.release + 0.1) * sr) as usize;
            let gate_n = (gate * sr) as usize;
            for i in 0..n {
                if i == gate_n {
                    env.release_env();
                }
                let running = env.tick();
                let drawn = shape.level(gate_n as f64 / sr, (i + 1) as f64 / sr);
                assert!((running - drawn).abs() < 0.01, "{shape:?} sample {i}: running {running}, drawn {drawn}");
            }
        }
    }

    /// The closed form against the ladder itself, fed a sine small enough
    /// that its saturators are unity: within a fraction of a decibel from
    /// the bass to well past the corner, with and without resonance.
    #[test]
    fn the_drawn_filter_is_the_running_filter() {
        let sr = 48_000.0;
        let corner = 1_000.0;
        // The ladder is asked for its corner by slider; find the slider that
        // lands on 1 kHz.
        let slider = (0..=10_000).map(|i| f64::from(i) / 10_000.0).min_by(|a, b| {
            (super::super::cutoff_hz(*a) - corner).abs().total_cmp(&(super::super::cutoff_hz(*b) - corner).abs())
        });
        let slider = slider.unwrap();
        let corner = super::super::cutoff_hz(slider);
        for resonance in [0.0, 0.5, 0.8] {
            for hz in [60.0, 300.0, 1_000.0, 2_000.0, 6_000.0] {
                let mut ladder = Ladder::new();
                let amp = 1e-4;
                let total = (sr * 0.5) as usize;
                let mut peak = 0.0f64;
                for i in 0..total {
                    let x = amp * (std::f64::consts::TAU * hz * i as f64 / sr).sin();
                    let y = ladder.process(x, slider, resonance, sr);
                    if i > total / 2 {
                        peak = peak.max(y.abs());
                    }
                }
                let measured = 20.0 * (peak / amp).log10();
                let drawn = ladder_response_db(hz, corner, resonance, sr);
                assert!((measured - drawn).abs() < 0.3, "res {resonance} at {hz} Hz: measured {measured:.2}, drawn {drawn:.2}");
            }
        }
    }
}
