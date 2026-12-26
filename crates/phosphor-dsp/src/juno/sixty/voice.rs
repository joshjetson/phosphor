//! One Juno-60 voice, and the panel in the units it runs on.

use crate::memo::Memo;

use super::super::dco::JunoDco;
use super::super::hpf::JunoHpf;
use super::super::ladder::JunoFilter;
use super::curves::{CUTOFF_OCTAVES, LFO_PITCH_CENTS};
use super::env_rc::{JunoEnvelope, JunoGate};

// ── Internal preset ──
//
// Physical units — seconds, hertz, normalised cutoff — because that is what
// the engine runs on. The panel block is the f32 parameter vector;
// `params_for_patch` loads a chart row into it and `active_patch` reads the
// whole block back out in these units, so every control stays live after a
// preset is loaded. `preset_round_trip` holds the two directions together.

/// Where the pulse width comes from. Roland's specification for the
/// instrument gives the switch as ENV/MANUAL/LFO — three positions, which is
/// one more than this had before the factory bank arrived using all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PwmSource {
    /// The LFO sweeps the width either side of square.
    Lfo = 0,
    /// The slider sets the width and nothing moves it.
    Manual = 1,
    /// The envelope sweeps the width, once per note.
    Env = 2,
}

impl PwmSource {
    /// Total: the switch is a public parameter, so anything can arrive here.
    pub(super) fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Lfo,
            2 => Self::Env,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct JunoPatch {
    // LFO
    pub(super) lfo_rate: f64,       // Hz
    pub(super) lfo_delay: f64,      // panel 0..1: hold and fade come from the measured table
    // DCO
    pub(super) lfo_to_pitch: f64,   // 0..1, full = ±1 semitone
    pub(super) pwm_depth: f64,      // width swing either side of square
    pub(super) pwm_mode: PwmSource,
    pub(super) pulse: bool,
    pub(super) saw: bool,
    pub(super) sub_level: f64,
    pub(super) noise_level: f64,
    pub(super) range: u8,           // 0 = 16', 1 = 8', 2 = 4'
    // HPF
    pub(super) hpf: u8,             // 0 = off, 1-3 = 154/339/720 Hz
    // VCF
    pub(super) cutoff: f64,
    pub(super) resonance: f64,
    pub(super) env_mod: f64,        // signed: the polarity switch is the sign
    pub(super) lfo_to_filter: f64,
    pub(super) key_follow: f64,     // 1.0 = one octave of cutoff per octave of keyboard
    // VCA
    pub(super) vca_gate: bool,
    pub(super) level: f64,
    // ENV
    pub(super) attack: f64, pub(super) decay: f64, pub(super) sustain: f64, pub(super) release: f64,  // seconds
    // CHORUS
    pub(super) chorus: u8,          // 0 = off, 1 = I, 2 = II, 3 = I+II
}

// ── Voice ──

/// Every voice's contribution is halved on the way out of the VCA, which is
/// where the six-voice sum gets its room.
const VOICE_TRIM: f64 = 0.5;

#[derive(Debug, Clone)]
pub(super) struct JunoVoice {
    dco: JunoDco,
    hpf: JunoHpf,
    filter: JunoFilter,
    env: JunoEnvelope,
    gate: JunoGate,
    pub(super) note: u8,
    /// [`note_to_freq`] of `note` in the range last asked for: a `powf` a
    /// note rather than a sample.
    note_hz: Memo<(u8, u8), f64>,
    pub(super) age: u64,
    sample_rate: f64,
}

impl JunoVoice {
    pub(super) fn new(sr: f64) -> Self {
        Self {
            dco: JunoDco::new(),
            hpf: JunoHpf::new(),
            filter: JunoFilter::new(),
            env: JunoEnvelope::new(sr),
            gate: JunoGate::new(sr),
            note: 255,
            note_hz: Memo::new(),
            age: 0,
            sample_rate: sr,
        }
    }

    pub(super) fn note_on(&mut self, note: u8, patch: &JunoPatch, age: u64) {
        self.note = note;
        self.age = age;
        self.env.set_times(patch.attack, patch.decay, patch.release);
        self.env.sustain = patch.sustain;
        self.env.trigger();
        self.filter.start(patch.resonance);
        self.hpf.reset();
    }

    pub(super) fn note_off(&mut self) { self.env.release_env(); }
    pub(super) fn kill(&mut self) {
        self.note = 255;
        self.env.kill();
        self.filter.reset();
        self.hpf.reset();
        self.gate.reset();
    }
    pub(super) fn is_sounding(&self) -> bool { self.env.is_active() }
    pub(super) fn is_held(&self) -> bool { self.env.is_held() }

    /// Process one sample. Returns mono output (pre-chorus).
    pub(super) fn tick(&mut self, patch: &JunoPatch, lfo_out: f64, noise: f64) -> f64 {
        if !self.is_sounding() { return 0.0; }

        let sr = self.sample_rate;
        let (note, range) = (self.note, patch.range);
        let freq = self.note_hz.get((note, range), || note_to_freq(note, range));

        // The three time sliders are live, so a note already sounding follows
        // them; the coefficients behind them are only recomputed when one moves.
        self.env.set_times(patch.attack, patch.decay, patch.release);

        // LFO pitch modulation. Skipped rather than raised to the power of
        // zero when the DCO's LFO slider is down, which is most patches.
        let modulated_freq = if patch.lfo_to_pitch > 0.0 {
            let pitch_mod = lfo_out * patch.lfo_to_pitch * LFO_PITCH_CENTS;
            freq * 2.0f64.powf(pitch_mod / 1200.0)
        } else {
            freq
        };
        self.dco.set_freq(modulated_freq, sr);

        // Envelope, before the DCO because the PWM switch's third position
        // hands it to the comparator.
        let env_val = self.env.tick();

        // Pulse width: the comparator threshold comes from the LFO, from the
        // slider alone, or from the envelope, as the PWM switch says. The two
        // moving sources start from square; the slider is the direction the
        // panel's own scale runs, up for narrower.
        let effective_pw = match patch.pwm_mode {
            PwmSource::Lfo => 0.5 + lfo_out * patch.pwm_depth,
            PwmSource::Manual => 0.5 - patch.pwm_depth,
            PwmSource::Env => 0.5 - env_val * patch.pwm_depth,
        };

        let (saw, pulse, sub) = self.dco.tick(effective_pw);

        // The DCO mixer: two switches and two faders.
        let mut mixed = 0.0;
        let mut weight = 0.0;
        if patch.saw { mixed += saw; weight += 1.0; }
        if patch.pulse { mixed += pulse; weight += 1.0; }
        mixed += sub * patch.sub_level;
        weight += patch.sub_level;
        mixed += noise * patch.noise_level;
        weight += patch.noise_level;
        // Scale so that adding a source raises the level rather than the peak.
        if weight > 1.0 { mixed /= weight.sqrt(); }

        // HPF, ahead of the VCF as on the voice board
        let source = self.hpf.process(mixed, patch.hpf, sr);

        // Filter cutoff: panel + envelope + keyboard + LFO. Key follow is in
        // octaves of cutoff per octave of keyboard, so it has to be scaled by
        // how many octaves the cutoff slider spans.
        let key_follow =
            (f64::from(self.note) - 60.0) / 12.0 / CUTOFF_OCTAVES * patch.key_follow;
        let effective_cutoff = (patch.cutoff
            + env_val * patch.env_mod
            + key_follow
            + lfo_out * patch.lfo_to_filter
        ).clamp(0.0, 1.0);

        let filtered = self.filter.process(source, effective_cutoff, patch.resonance, sr);

        // VCA
        let gate = self.gate.tick(self.env.is_held());
        let vca = if patch.vca_gate {
            // A gated voice is finished when the gate has closed, whatever the
            // envelope is still doing for the filter.
            if !self.env.is_held() && gate < 1e-4 { self.env.kill(); }
            gate
        } else {
            env_val
        };
        filtered * vca * VOICE_TRIM
    }
}

/// Note to hertz, through the DCO range switch: 16', 8' or 4'.
pub(super) fn note_to_freq(note: u8, range: u8) -> f64 {
    let octave = match range { 0 => 0.5, 2 => 2.0, _ => 1.0 };
    440.0 * 2.0f64.powf((f64::from(note) - 69.0) / 12.0) * octave
}
