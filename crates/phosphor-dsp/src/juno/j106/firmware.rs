//! The voice CPU: one pass of its main loop, the 4.23 ms tick that computes
//! every control voltage the six voices use.
//!
//! State is kept as the CPU keeps it — the envelopes in fourteen bits, the
//! LFO as a counter, pitch in 256ths of a semitone, the cutoff as a CV count
//! — and what comes out of a tick is each voice's four voltages in the
//! units the audio side wants: the VCA level, the cutoff in hertz, the
//! pitch in hertz and the pulse width. Between ticks the audio side ramps
//! each voltage to its next value, as the sample-and-holds and their RC
//! filters on the voice board do.
//!
//! A tick is bounded work: six voices, a handful of multiplies and two
//! `exp2`s each, no allocation.

use crate::switch::selector;

use super::curves::{
    self, CV_FULL, DCO_LFO_SEMITONES, ENV_FULL, LFO_FULL, PW_SWING, VCF_BEND_FULL_CV, VCF_LFO_FULL_CV,
};
use super::super::bender::Bender;
use super::env_digital::{DigitalEnv, EnvSettings};
use super::panel::{
    byte, BEND_DCO_MAX_SEMITONES, PARAM_COUNT, P_ATTACK, P_BEND_DCO, P_BEND_VCF, P_CUTOFF, P_DCO_LFO, P_DECAY, P_ENV_MOD,
    P_ENV_POLARITY, P_KEY_FOLLOW, P_LFO_DELAY, P_LFO_MOD, P_LFO_RATE, P_PORTA, P_PORTA_TIME, P_PWM,
    P_PWM_MODE, P_RELEASE, P_SUSTAIN, P_VCA_MODE, P_VCF_LFO,
};

pub(super) const VOICES: usize = 6;

/// Middle C's pitch in the CPU's units, where keyboard follow is centred.
const KEY_CENTRE: i32 = 0x1680;

/// What one tick asks of one voice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cv {
    /// 0 to 1.
    pub(super) vca: f64,
    pub(super) cutoff_hz: f64,
    pub(super) pitch_hz: f64,
    /// The pulse's duty, 0.5 to 0.95.
    pub(super) pulse_width: f64,
}

impl Cv {
    pub(super) const SILENT: Self = Self { vca: 0.0, cutoff_hz: 0.0, pitch_hz: 440.0, pulse_width: 0.5 };
}

/// The panel as the firmware reads it: every slider byte already turned
/// into the step, multiplier or count the tick uses. Worked out when the
/// panel changes, not per tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Settings {
    pub(super) env: EnvSettings,
    pub(super) vca_gate: bool,
    lfo_step: u16,
    lfo_hold_ticks: u32,
    lfo_fade_ticks: u32,
    dco_lfo_depth: u16,
    lfo_mod_depth: u16,
    /// The pulse width follows the LFO rather than standing still.
    pwm_lfo: bool,
    pwm_depth: f64,
    /// The range switch, in semitones.
    range: i32,
    cutoff_cv: i32,
    /// The envelope's amount, signed by the polarity switch, as `2 · byte`.
    env_mod: i32,
    vcf_lfo: f64,
    /// Keyboard follow as `2 · byte`.
    key_follow: i32,
    bend_vcf: f64,
    bend_dco_semitones: f64,
    /// 1/256ths of a semitone a tick; 0 is no glide.
    portamento_step: i32,
}

impl Settings {
    pub(super) fn from_panel(p: &[f32; PARAM_COUNT]) -> Self {
        let b = |index: usize| byte(p[index]);
        Self {
            env: EnvSettings {
                attack_step: curves::attack_step(b(P_ATTACK)),
                decay_multiplier: curves::decay_multiplier(b(P_DECAY)),
                sustain: curves::sustain_level(b(P_SUSTAIN)),
                release_multiplier: curves::decay_multiplier(b(P_RELEASE)),
            },
            vca_gate: selector(p[P_VCA_MODE], 2) == 1,
            lfo_step: curves::lfo_step(b(P_LFO_RATE)),
            lfo_hold_ticks: curves::lfo_hold_ticks(b(P_LFO_DELAY)),
            lfo_fade_ticks: curves::lfo_fade_ticks(b(P_LFO_DELAY)),
            dco_lfo_depth: curves::lfo_depth(b(P_DCO_LFO)),
            lfo_mod_depth: curves::lfo_depth(b(P_LFO_MOD)),
            pwm_lfo: selector(p[P_PWM_MODE], 2) == 0,
            pwm_depth: curves::pwm_depth(b(P_PWM)),
            range: super::panel::key_shift(p),
            cutoff_cv: i32::from(b(P_CUTOFF)) * 128,
            env_mod: i32::from(b(P_ENV_MOD)) * 2 * if selector(p[P_ENV_POLARITY], 2) == 1 { -1 } else { 1 },
            vcf_lfo: f64::from(b(P_VCF_LFO)) / 127.0 * VCF_LFO_FULL_CV,
            key_follow: i32::from(b(P_KEY_FOLLOW)) * 2,
            bend_vcf: f64::from(b(P_BEND_VCF)) / 127.0 * VCF_BEND_FULL_CV,
            bend_dco_semitones: selector(p[P_BEND_DCO], BEND_DCO_MAX_SEMITONES + 1) as f64,
            portamento_step: if selector(p[P_PORTA], 2) == 1 {
                i32::from(curves::portamento_step(b(P_PORTA_TIME)))
            } else {
                0
            },
        }
    }
}

// ── LFO ──

/// The triangle: a counter climbing and falling between 0 and full scale by
/// a fixed step a tick, and a sign that flips every second ramp. Its rate
/// comes in whole ticks per ramp, which is why its fast end steps.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lfo {
    count: u16,
    rising: bool,
    negative: bool,
}

impl Lfo {
    pub(super) const fn new() -> Self {
        Self { count: 0, rising: true, negative: false }
    }

    /// One tick: the triangle's value, ±`LFO_FULL`.
    pub(super) fn tick(&mut self, step: u16) -> i32 {
        if self.rising {
            self.count = (self.count + step).min(LFO_FULL);
            self.rising = self.count < LFO_FULL;
        } else {
            self.count = self.count.saturating_sub(step);
            if self.count == 0 {
                self.rising = true;
                self.negative = !self.negative;
            }
        }
        let value = i32::from(self.count);
        if self.negative { -value } else { value }
    }
}

/// The LFO's delay: silent for the hold, then a straight fade to full.
/// Started by the first key after every key was up, and left alone while
/// any key is still down, so a note added to a chord does not restart it.
#[derive(Debug, Clone, Copy)]
pub(super) struct LfoDelay {
    /// Ticks since the delay was last started.
    ticks: u32,
}

impl LfoDelay {
    /// Long since started: the LFO at full until a key starts it over.
    pub(super) const fn new() -> Self {
        Self { ticks: u32::MAX }
    }

    pub(super) fn rearm(&mut self) {
        self.ticks = 0;
    }

    /// One tick: how much of the LFO comes through, 0 to `LFO_FULL` —
    /// nothing for `hold` ticks, then a straight line to full over `fade`.
    pub(super) fn tick(&mut self, hold: u32, fade: u32) -> u16 {
        self.ticks = self.ticks.saturating_add(1);
        if self.ticks <= hold {
            return 0;
        }
        let into = self.ticks - hold;
        if into >= fade {
            LFO_FULL
        } else {
            (u32::from(LFO_FULL) * into / fade) as u16
        }
    }
}

// ── Voices ──

/// What the CPU keeps for one voice.
#[derive(Debug, Clone, Copy)]
pub(super) struct VoiceCpu {
    pub(super) env: DigitalEnv,
    pub(super) note: u8,
    /// Whether the voice's key is down, which the VCA's GATE position plays.
    pub(super) gate: bool,
    /// The pitch portamento has reached, in 256ths of a semitone; `None`
    /// until the voice first plays, so its first note does not glide in
    /// from nowhere.
    glide: Option<i32>,
}

impl VoiceCpu {
    const fn new() -> Self {
        Self { env: DigitalEnv::new(), note: 0, gate: false, glide: None }
    }

    /// One tick for this voice. `lfo` is the LFO through its delay, which is
    /// what the panel's depths read; `wave` is the LFO itself, which the
    /// lever's push brings in at once — the delay shapes the panel's
    /// vibrato, not the player's hand.
    fn tick(&mut self, s: &Settings, lfo: i32, wave: i32, lever: Bender) -> Cv {
        let level = self.env.tick(&s.env);
        let vca = if s.vca_gate { f64::from(u8::from(self.gate)) } else { f64::from(level) / f64::from(ENV_FULL) };

        // Pitch: portamento walks toward the key a fixed step a tick.
        let target = i32::from(self.note) * 256;
        let glide = match (self.glide, s.portamento_step) {
            (Some(from), step) if step > 0 => {
                if from < target { (from + step).min(target) } else { (from - step).max(target) }
            }
            _ => target,
        };
        self.glide = Some(glide);

        let lfo_norm = f64::from(lfo) / f64::from(LFO_FULL);
        let wave_norm = f64::from(wave) / f64::from(LFO_FULL);
        // The lever's push adds the LFO MOD slider's depth to the panel's,
        // the two together held to the depth table's top.
        let panel_depth = f64::from(s.dco_lfo_depth);
        let lever_depth = (lever.wheel * f64::from(s.lfo_mod_depth)).min(255.0 - panel_depth);
        let semitones = f64::from(glide) / 256.0
            + f64::from(s.range)
            + (lfo_norm * panel_depth + wave_norm * lever_depth) / 255.0 * DCO_LFO_SEMITONES
            + lever.bend * s.bend_dco_semitones;
        let pitch_hz = 440.0 * ((semitones - 69.0) / 12.0).exp2();

        // The cutoff CV: the slider, the envelope, the LFO, the keyboard and
        // the lever, summed and held to the converter's range.
        let key = (((glide * 3 / 8) - KEY_CENTRE) * s.key_follow) >> 8;
        let env = (i32::from(level) * s.env_mod) >> 8;
        let swing = (lfo_norm * s.vcf_lfo + lever.bend * s.bend_vcf).round() as i32;
        let cv = (s.cutoff_cv + env + key + swing).clamp(0, CV_FULL);

        let sweep = if s.pwm_lfo { 0.5 * (lfo_norm + 1.0) } else { 1.0 };
        Cv {
            vca,
            cutoff_hz: curves::cutoff_hz(cv),
            pitch_hz,
            pulse_width: 0.5 + PW_SWING * s.pwm_depth * sweep,
        }
    }
}

/// The whole CPU: the LFO, its delay, and six voices.
#[derive(Debug, Clone)]
pub(super) struct Firmware {
    lfo: Lfo,
    delay: LfoDelay,
    pub(super) voices: [VoiceCpu; VOICES],
}

impl Firmware {
    pub(super) const fn new() -> Self {
        Self { lfo: Lfo::new(), delay: LfoDelay::new(), voices: [VoiceCpu::new(); VOICES] }
    }

    /// Start the LFO's delay over: the first key after every key was up.
    pub(super) fn rearm_delay(&mut self) {
        self.delay.rearm();
    }

    pub(super) fn key_on(&mut self, voice: usize, note: u8, retrigger: bool) {
        let v = &mut self.voices[voice];
        v.note = note;
        v.gate = true;
        if retrigger {
            v.env.key_on();
        }
    }

    pub(super) fn key_off(&mut self, voice: usize) {
        let v = &mut self.voices[voice];
        v.gate = false;
        v.env.key_off();
    }

    /// Every voice back to how it powered up: silent, key up, and with no
    /// last pitch, so the first note after does not glide in.
    pub(super) fn kill(&mut self) {
        self.voices = [VoiceCpu::new(); VOICES];
    }

    /// Whether no voice can open its VCA until a key goes down: every key
    /// up and every envelope at nothing, so neither position of the VCA
    /// switch has anything to play.
    pub(super) fn is_silent(&self) -> bool {
        self.voices.iter().all(|v| !v.gate && v.env.level == 0)
    }

    /// One pass of the main loop: every voice's voltages into `out`.
    pub(super) fn tick(&mut self, s: &Settings, lever: Bender, out: &mut [Cv; VOICES]) {
        let triangle = self.lfo.tick(s.lfo_step);
        let amount = self.delay.tick(s.lfo_hold_ticks, s.lfo_fade_ticks);
        let lfo = triangle * i32::from(amount) / i32::from(LFO_FULL);
        for (voice, cv) in self.voices.iter_mut().zip(out.iter_mut()) {
            *cv = voice.tick(s, lfo, triangle, lever);
        }
    }
}
