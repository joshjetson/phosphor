//! The carrier's way in: where it comes from, the noise and hiss put into
//! it, whether it is sounding at all, and its quadrature pair for the
//! synthesis.
//!
//! A change of carrier crossfades over 10 ms, the old one fading as the new
//! one comes in, so switching from the synth to the robot mid-word is not a
//! click. Between the robot and the two that follow the voice there is
//! nothing to fade: they are one oscillator, and the pitch glides.

use crate::glide::Smoother;
use crate::noise::Noise;

use super::carrier::BuiltIn;
use super::follow::one_pole;
use super::gate::{GateSettings, LevelGate};
use super::params::Carrier;
use super::quadrature::Quadrature;
use super::voice::VoiceSample;

/// How long a change of carrier crossfades.
const SWITCH_S: f64 = 0.010;

/// The carrier gate: −60 dBFS on a millisecond's window, opening in a
/// millisecond.
const GATE_DB: f64 = -60.0;
const GATE_WINDOW_S: f64 = 0.001;

/// The carrier's level, for matching the hiss and the noise to it.
const LEVEL_S: f64 = 0.010;

/// White noise from −1 to 1 has an RMS of 1/√3: this lifts it to one.
const NOISE_TO_RMS: f64 = 1.732_050_8;

/// Which carriers are one source, and need no crossfade between them.
fn family(kind: Carrier) -> u8 {
    match kind {
        Carrier::Track => 0,
        Carrier::Noise => 1,
        Carrier::Robot | Carrier::Follow | Carrier::Tuned => 2,
    }
}

/// One sample of the carrier, as everything after it reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct CarrierSample {
    /// As it is, for the dry carrier in the mix.
    pub(super) dry: (f32, f32),
    /// Its quadrature pair, with the hiss and noise, for the synthesis.
    pub(super) pair: (f32, f32),
    /// The carrier gate's gain, or one when the gate is not asked for.
    pub(super) present: f64,
}

/// The carrier's way in, at one rate.
pub(super) struct CarrierIn {
    built_in: BuiltIn,
    sounding: Carrier,
    /// The carrier being faded out, and how far the fade has gone.
    leaving: Option<(Carrier, f32)>,
    switch_step: f32,
    level: f64,
    level_a: f64,
    hiss_noise: Noise,
    blend_noise: Noise,
    pub(super) hiss: Smoother,
    pub(super) noise: Smoother,
    gate: LevelGate,
    gate_settings: GateSettings,
    pair: Quadrature,
    sample_rate: f64,
}

impl CarrierIn {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            built_in: BuiltIn::new(fs),
            sounding: Carrier::Track,
            leaving: None,
            switch_step: (1.0 / (SWITCH_S * fs)) as f32,
            level: 0.0,
            level_a: f64::from(one_pole(LEVEL_S, fs)),
            hiss_noise: Noise::new(0x6815),
            blend_noise: Noise::new(0xb1e2),
            hiss: Smoother::default(),
            noise: Smoother::default(),
            gate: LevelGate::default(),
            gate_settings: GateSettings::new(GATE_DB, GATE_WINDOW_S, (GATE_WINDOW_S, 0.015), fs),
            pair: Quadrature::new(fs),
            sample_rate: fs,
        }
    }

    /// The carrier gate closes at the voice's own release time.
    pub(super) fn set_release(&mut self, seconds: f64) {
        self.gate_settings = GateSettings::new(GATE_DB, GATE_WINDOW_S, (GATE_WINDOW_S, seconds), self.sample_rate);
    }

    /// Sound `kind` from now, with nothing to fade from.
    pub(super) fn snap(&mut self, kind: Carrier) {
        self.sounding = kind;
        self.leaving = None;
    }

    pub(super) fn reset(&mut self) {
        self.built_in.reset();
        self.leaving = None;
        self.level = 0.0;
        self.hiss_noise = Noise::new(0x6815);
        self.blend_noise = Noise::new(0xb1e2);
        self.gate.reset();
        self.pair.reset();
    }

    /// The pitch a following carrier last heard, hertz.
    pub(super) fn heard(&self) -> Option<f64> {
        self.built_in.heard()
    }

    /// One carrier sample from `kind`: the track's `track`, or one the
    /// vocoder makes on `note` hearing `voice`.
    #[inline]
    fn source(&mut self, kind: Carrier, note: f64, track: (f32, f32), voice: f64) -> ((f32, f32), f64) {
        if kind.is_built_in() {
            let c = self.built_in.tick(kind, note, voice);
            ((c as f32, c as f32), c)
        } else {
            (track, 0.5 * (f64::from(track.0) + f64::from(track.1)))
        }
    }

    /// The quadrature pair to rest, for the idle path: nothing reads it,
    /// and it starts again from rest.
    pub(super) fn rest_pair(&mut self) {
        self.pair.reset();
    }

    /// One sample: `kind` on `note`, the track's `track`, the `voice`;
    /// `gated` whether the carrier gate is asked for; `idles` whether the
    /// synthesis is resting, which needs no pair; `smooth_a` the controls'
    /// glide.
    #[inline]
    pub(super) fn tick(
        &mut self,
        (kind, note): (Carrier, f64),
        track: (f32, f32),
        voice: &VoiceSample,
        (gated, idles): (bool, bool),
        smooth_a: f64,
    ) -> CarrierSample {
        if kind != self.sounding {
            if family(kind) != family(self.sounding) {
                self.leaving = Some((self.sounding, 0.0));
            }
            self.sounding = kind;
        }
        let (mut dry, mut mono) = self.source(self.sounding, note, track, voice.coupled);
        if let Some((old, x)) = self.leaving {
            let (then_dry, then_mono) = self.source(old, note, track, voice.coupled);
            dry = (then_dry.0 + x * (dry.0 - then_dry.0), then_dry.1 + x * (dry.1 - then_dry.1));
            mono = then_mono + f64::from(x) * (mono - then_mono);
            let x = x + self.switch_step;
            self.leaving = (x < 1.0).then_some((old, x));
        }
        self.level += self.level_a * (mono * mono - self.level);
        let matched = self.level.sqrt() * NOISE_TO_RMS;
        let hiss = self.hiss.advance(smooth_a) * voice.unvoiced * matched * self.hiss_noise.tick();
        let blend = self.noise.advance(smooth_a) * matched * self.blend_noise.tick();
        let present = if gated && !self.sounding.is_built_in() { self.gate.tick(mono, &self.gate_settings) } else { 1.0 };
        if idles {
            return CarrierSample { dry, pair: (0.0, 0.0), present };
        }
        let (i, q) = self.pair.tick(mono + present * (hiss + blend));
        CarrierSample { dry, pair: (i as f32, q as f32), present }
    }

    pub(super) fn flush_below(&mut self, floor: f64) {
        self.pair.flush_below(floor);
        self.gate.flush_below(floor);
        if self.level < floor {
            self.level = 0.0;
        }
    }
}
