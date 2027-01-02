//! Roland Juno-60 style single-DCO poly synthesizer with BBD chorus.
//!
//! The whole front panel, in the order it appears on the instrument: LFO,
//! DCO, HPF, VCF, VCA, ENV, CHORUS. One DCO per voice (falling saw, pulse
//! phase-locked to it, divide-by-two sub, noise), the four-position
//! non-resonant HPF, an IR3109 four-pole low-pass, one ADSR shared by the
//! filter and the amplifier, and the BBD chorus in its three modes. A
//! keyboard's pitch wheel bends a whole tone either way and its mod wheel
//! brings the LFO in on the pitch, as the 60's bender lever does.
//!
//! Where a number here came from a measurement of the real instrument it says
//! so at the constant. The measurements are Andy Harman's Juno-60 analysis
//! (github.com/pendragon-andyh/Juno60), which is a slider-by-slider capture of
//! a working unit rather than a reading of the service notes.
//!
//! The preset bank is the instrument's own: all 56 factory patches, 11 to 78,
//! read off Roland's published patch charts. Every slider position and switch
//! state in `BANK` was measured from the printed panel of its chart rather
//! than dialled in by ear, which is why the presets are held in panel units
//! here and converted to seconds and hertz on the way into the engine — the
//! chart records where the cap sat, and the seconds are what that means.

mod bank;
mod circuits;
mod curves;
mod env_rc;
mod lfo;
mod panel;
mod pictures;
mod voice;

#[cfg(test)]
mod tests;

pub use bank::{patch_index, patch_knob, PATCH_COUNT, PATCH_LABELS, PATCH_NAMES, PATCH_NUMBERS};
pub(crate) use circuits::CHORUS as JUNO_60_CHORUS;
pub use panel::*;
pub use pictures::{amp_env, filter_corner_hz, filter_db, filter_env, lfo_picture, osc_picture, picture_controls};

use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::bbd_chorus::BbdChorus;
use crate::dc_block::{Coupling, DcBlock};
use crate::level::soft_saturate;
use crate::midi::{in_order, MAX_EVENTS};
use crate::switch::{knob_for, selector};

use super::bender::Bender;
use super::noise::NoiseGen;
use super::switches;
use super::COUPLING_HZ;
use bank::BANK;
use circuits::CHORUS;
use curves::*;
use lfo::JunoLfo;
use voice::*;

#[cfg(test)]
use super::{dco::JunoDco, TWO_PI};
#[cfg(test)]
use crate::ladder::Ladder;
#[cfg(test)]
use circuits::{chorus_mode, exact_gain, table_gain, JunoFilter, JunoHpf, HPF_CORNERS};
#[cfg(test)]
use env_rc::{EnvStage, JunoEnvelope};

const MAX_VOICES: usize = 6;

/// The pitch wheel's reach, either way: a whole tone, what a keyboard's
/// wheel is expected to do. The 60's own bender has a DCO sensitivity
/// slider that this panel does not carry, so its reach is fixed here.
const BEND_CENTS: f64 = 200.0;

/// The vibrato the mod wheel brings in at the top, as a share of the DCO
/// LFO slider's full travel: half of it, ±50 cents, as pushing the 60's
/// lever brings the LFO in. It adds to the slider's own vibrato, the two
/// together held to the slider's full depth, and it is not held back by
/// the LFO delay, which shapes the panel's vibrato and not the player's
/// hand.
const WHEEL_VIBRATO: f64 = 0.5;

/// Fixed headroom trim on the chorus output, applied after the level slider.
///
/// Sized on ordinary playing, in step with the other four — see `OUTPUT_TRIM`
/// in dx7.rs, which carries the full reasoning. The trim lands this synth's
/// median patch at the same loudness as theirs.
///
/// It moved when the factory bank replaced the hand-voiced one, because that
/// is what it is for: the factory patches use their LEVEL slider as a mix
/// control and sit at 0.51 in the middle of the bank where every hand-voiced
/// patch had been left at 0.75, so the same trim put the whole instrument
/// 3.9 dB below the other four. `instruments_are_level_matched` is the
/// assertion that noticed.
///
/// Measured across all 56 on an eight-note chord at velocity 127: the loudest
/// attack is 38 GLOCKEN at 0.386 out of the instrument, and the loudest sample
/// anywhere is 77 SURF at 0.745, which arrives 4.7 s into the chord because
/// the patch is a noise wash swept by an 0.31 Hz LFO. Held for thirty seconds
/// it goes no further. Six voices, so an eight-note chord steals two of them —
/// these are six-voice peaks. Nothing in the bank reaches the saturator's
/// knee, so every patch on every voicing is the trimmed voice sum sample for
/// sample.
///
/// Raised from 0.277 when the pulse was coupled into the filter: the DC
/// level a narrowed pulse used to leave on 31 of the patches had been
/// counted as loudness, and with it gone the bank's median by triad RMS
/// measured 2 dB down. Raised by as much as keeps 77 SURF, the loudest
/// sample in the bank, under the knee (0.742 on the scan's chord): the
/// median comes back to within 1.2 dB of where it stood.
const OUTPUT_TRIM: f32 = 0.305;

// ── Juno-60 Synth ──

pub struct Juno60Synth {
    voices: Vec<JunoVoice>,
    lfo: JunoLfo,
    chorus: Option<BbdChorus>,
    /// The voice sum's coupling capacitor, and its pole at the rate.
    coupling: DcBlock,
    coupling_pole: f64,
    /// The output jack's own coupling, after the chorus. The lines bend
    /// what they carry, and a bend on a lopsided wave leaves an offset the
    /// voice sum's coupling cannot see.
    output: Coupling,
    noise: NoiseGen,
    sample_rate: f64,
    pub params: [f32; PARAM_COUNT],
    voice_counter: u64,
    last_patch_index: usize,
    bender: Bender,
}

impl Juno60Synth {
    pub fn new() -> Self {
        let mut s = Self {
            voices: Vec::new(),
            lfo: JunoLfo::new(),
            chorus: None,
            coupling: DcBlock::new(),
            coupling_pole: DcBlock::coefficient(COUPLING_HZ, 44_100.0),
            output: Coupling::new(44_100.0),
            noise: NoiseGen::new(44100.0),
            sample_rate: 44100.0,
            params: PARAM_DEFAULTS,
            voice_counter: 0,
            last_patch_index: usize::MAX,
            bender: Bender::default(),
        };
        s.sync_params_from_patch();
        s
    }

    fn current_patch_index(&self) -> usize {
        selector(self.params[P_PATCH], PATCH_COUNT)
    }

    /// The whole panel as the factory chart for this patch sets it.
    ///
    /// A straight copy for the sliders — the chart's readings are panel
    /// positions already — and a midpoint for each switch, so that a switch
    /// loaded from a preset sits where [`step_discrete`] would leave it.
    pub fn params_for_patch(patch_value: f32) -> [f32; PARAM_COUNT] {
        let c = &BANK[selector(patch_value, PATCH_COUNT)];
        let mut params = [0.0f32; PARAM_COUNT];
        params[P_PATCH] = patch_value;
        params[P_LFO_RATE] = c.lfo[0];
        params[P_LFO_DELAY] = c.lfo[1];
        params[P_DCO_LFO] = c.dco[0];
        params[P_PWM] = c.dco[1];
        params[P_PWM_MODE] = knob_for(c.pwm_mode as usize, 3);
        params[P_PULSE] = knob_for(usize::from(c.waves[0]), 2);
        params[P_SAW] = knob_for(usize::from(c.waves[1]), 2);
        // The sub is a button and a fader on the instrument and a fader alone
        // here, so a sub switched out is a fader at zero. Three patches leave
        // the fader up with the button out; taking the chart at face value
        // would give them an octave of bottom end they do not have.
        params[P_SUB] = if c.waves[2] { c.dco[2] } else { 0.0 };
        params[P_NOISE] = c.dco[3];
        params[P_RANGE] = knob_for(c.range as usize, 3);
        params[P_HPF] = knob_for(c.hpf as usize, 4);
        params[P_CUTOFF] = c.vcf[0];
        params[P_RESO] = c.vcf[1];
        params[P_ENV_POLARITY] = knob_for(usize::from(c.invert), 2);
        params[P_ENV_MOD] = c.vcf[2];
        params[P_VCF_LFO] = c.vcf[3];
        params[P_KEY_FOLLOW] = c.vcf[4];
        params[P_VCA_MODE] = knob_for(usize::from(c.gate), 2);
        params[P_LEVEL] = c.level;
        params[P_ATTACK] = c.env[0];
        params[P_DECAY] = c.env[1];
        params[P_SUSTAIN] = c.env[2];
        params[P_RELEASE] = c.env[3];
        params[P_CHORUS] = knob_for(c.chorus as usize, 4);
        params
    }

    fn sync_params_from_patch(&mut self) {
        let idx = self.current_patch_index();
        if idx == self.last_patch_index { return; }
        self.last_patch_index = idx;
        let new_params = Self::params_for_patch(self.params[P_PATCH]);
        for (i, &v) in new_params.iter().enumerate() {
            if i != P_PATCH { self.params[i] = v; }
        }
    }

    fn next_age(&mut self) -> u64 { self.voice_counter += 1; self.voice_counter }

    fn allocate_voice(&mut self) -> usize {
        if let Some(i) = self.voices.iter().position(|v| !v.is_sounding()) { return i; }
        if let Some((i, _)) = self.voices.iter().enumerate()
            .filter(|(_, v)| !v.is_held()).min_by_key(|(_, v)| v.age) { return i; }
        self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map(|(i, _)| i).unwrap_or(0)
    }

    fn release_note(&mut self, note: u8) {
        for v in &mut self.voices { if v.note == note && v.is_held() { v.note_off(); } }
    }

    fn any_key_held(&self) -> bool {
        self.voices.iter().any(JunoVoice::is_held)
    }

    fn kill_all(&mut self) {
        for v in &mut self.voices { v.kill(); }
        self.coupling.reset();
        self.output.reset();
        if let Some(ref mut chorus) = self.chorus { chorus.clear(); }
    }

    /// The block's panel, and the LFO set to its rate and delay: what every
    /// block does first, run or rested.
    fn follow_panel(&mut self) -> JunoPatch {
        let patch = self.active_patch();
        self.lfo.rate = patch.lfo_rate;
        let (hold, fade) = lfo_delay_times(patch.lfo_delay);
        self.lfo.hold = hold;
        self.lfo.fade = fade;
        patch
    }

    /// The panel as it stands, in the units the engine works in. Every control
    /// is live — the preset is only where the knobs started.
    fn active_patch(&self) -> JunoPatch {
        let p = &self.params;
        let pwm = f64::from(p[P_PWM]);
        let env_sign = if selector(p[P_ENV_POLARITY], 2) == 1 { -1.0 } else { 1.0 };
        JunoPatch {
            lfo_rate: lfo_hz(f64::from(p[P_LFO_RATE])),
            lfo_delay: f64::from(p[P_LFO_DELAY]),
            lfo_to_pitch: f64::from(p[P_DCO_LFO]),
            pwm_depth: pwm * PW_SWING,
            pwm_mode: PwmSource::from_index(selector(p[P_PWM_MODE], 3)),
            pulse: selector(p[P_PULSE], 2) == 1,
            saw: selector(p[P_SAW], 2) == 1,
            sub_level: f64::from(p[P_SUB]),
            noise_level: f64::from(p[P_NOISE]),
            range: selector(p[P_RANGE], 3) as u8,
            hpf: selector(p[P_HPF], 4) as u8,
            cutoff: f64::from(p[P_CUTOFF]),
            resonance: f64::from(p[P_RESO]),
            env_mod: env_sign * f64::from(p[P_ENV_MOD]),
            lfo_to_filter: f64::from(p[P_VCF_LFO]),
            key_follow: f64::from(p[P_KEY_FOLLOW]),
            vca_gate: selector(p[P_VCA_MODE], 2) == 1,
            level: f64::from(p[P_LEVEL]),
            attack: attack_seconds(f64::from(p[P_ATTACK])),
            decay: decay_seconds(f64::from(p[P_DECAY])),
            sustain: f64::from(p[P_SUSTAIN]),
            release: decay_seconds(f64::from(p[P_RELEASE])),
            chorus: switches::chorus(p[P_CHORUS]) as u8,
        }
    }
}

impl Default for Juno60Synth {
    fn default() -> Self { Self::new() }
}

impl Plugin for Juno60Synth {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "Juno-60".into(), version: "0.1.0".into(),
                     author: "Phosphor".into(), category: PluginCategory::Instrument }
    }

    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.sample_rate = sample_rate;
        self.voices = (0..MAX_VOICES).map(|index| JunoVoice::new(sample_rate, index)).collect();
        self.chorus = Some(BbdChorus::new(sample_rate));
        self.coupling_pole = DcBlock::coefficient(COUPLING_HZ, sample_rate);
        self.output = Coupling::new(sample_rate);
        self.noise = NoiseGen::new(sample_rate);
    }

    fn process(&mut self, _inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]) {
        if outputs.is_empty() { return; }

        let buf_len = outputs[0].len();
        let patch = self.follow_panel();
        let gain = (patch.level as f32) * OUTPUT_TRIM;
        let sr = self.sample_rate;

        let mut scratch = [0; MAX_EVENTS];
        let order = in_order(midi_events, &mut scratch);
        let mut ei = 0;

        let stereo = outputs.len() >= 2;

        for i in 0..buf_len {
            while ei < order.len() && midi_events[order[ei]].sample_offset as usize <= i {
                let ev = &midi_events[order[ei]];
                if self.bender.follow(ev) {
                    ei += 1;
                    continue;
                }
                match ev.status & 0xF0 {
                    0x90 => {
                        if ev.data2 > 0 {
                            let first_key = !self.any_key_held();
                            self.release_note(ev.data1);
                            let age = self.next_age();
                            let idx = self.allocate_voice();
                            self.voices[idx].note_on(ev.data1, &patch, age);
                            if first_key { self.lfo.trigger_delay(); }
                        } else {
                            self.release_note(ev.data1);
                        }
                    }
                    0x80 => self.release_note(ev.data1),
                    0xB0 => match ev.data1 {
                        120 => self.kill_all(),
                        123 => { for v in &mut self.voices { if v.is_held() { v.note_off(); } } }
                        _ => {}
                    }
                    _ => {}
                }
                ei += 1;
            }

            // Global LFO and the shared noise source
            let lfo_out = self.lfo.tick(sr);
            let noise_val = self.noise.tick();

            // The LFO's vibrato, the lever's and the pitch wheel, the same
            // ratio for every voice. Skipped when none of them moves the
            // pitch, which is most patches most of the time.
            let lever_depth = (self.bender.wheel * WHEEL_VIBRATO).min(1.0 - patch.lfo_to_pitch);
            let pitch_ratio = if patch.lfo_to_pitch > 0.0 || lever_depth > 0.0 || self.bender.bend != 0.0 {
                let vibrato = lfo_out * patch.lfo_to_pitch + self.lfo.wave() * lever_depth;
                ((vibrato * LFO_PITCH_CENTS + self.bender.bend * BEND_CENTS) / 1200.0).exp2()
            } else {
                1.0
            };

            // Sum all voices (mono)
            let mut mono = 0.0f32;
            for v in &mut self.voices {
                mono += v.tick(&patch, lfo_out, pitch_ratio, noise_val) as f32;
            }
            // No letting go of the coupling's tail, as on the Juno-106: the
            // chorus hisses while anything but exact zero reaches it.
            let mono = self.coupling.tick(f64::from(mono), self.coupling_pole) as f32;

            // BBD Chorus
            let (left, right) = if let Some(ref mut chorus) = self.chorus {
                chorus.play(mono, usize::from(patch.chorus), &CHORUS, sr)
            } else {
                (mono, mono)
            };

            // Bound both channels without hard clipping them. The trim above
            // keeps ordinary playing under the knee, so this is the identity
            // for everything except a patch pushed past it by the level knob.
            let left = soft_saturate(self.output.tick(0, left * gain));
            let right = soft_saturate(self.output.tick(1, right * gain));

            if stereo {
                outputs[0][i] = left;
                outputs[1][i] = right;
            } else {
                outputs[0][i] = (left + right) * 0.5;
            }
        }
    }

    /// No voice sounding and nothing left in the couplings or the chorus
    /// lines: a silent voice is not run at all, so silence in is silence
    /// out. What still turns — the LFO, the noise source, the chorus sweep —
    /// [`Plugin::rest`] turns.
    fn at_rest(&self) -> bool {
        !self.voices.iter().any(JunoVoice::is_sounding)
            && self.coupling.is_silent()
            && self.output.is_silent()
            && self.chorus.as_ref().is_none_or(|c| c.is_silent_at(switches::chorus(self.params[P_CHORUS]), &CHORUS))
    }

    /// The block's panel read as `process` reads it, then the LFO, the
    /// noise and the chorus sweep moved on `frames` samples, one sample at
    /// a time as `process` moves them.
    fn rest(&mut self, frames: usize) {
        let patch = self.follow_panel();
        let sr = self.sample_rate;
        for _ in 0..frames {
            self.lfo.tick(sr);
            self.noise.tick();
        }
        if let Some(chorus) = &mut self.chorus {
            chorus.idle_at(frames, usize::from(patch.chorus), &CHORUS, sr);
        }
    }

    fn parameter_count(&self) -> usize { PARAM_COUNT }

    fn parameter_info(&self, index: usize) -> Option<ParameterInfo> {
        if index >= PARAM_COUNT { return None; }
        Some(ParameterInfo {
            name: PARAM_NAMES[index].into(),
            min: 0.0, max: 1.0,
            default: PARAM_DEFAULTS[index],
            unit: match index {
                P_ATTACK | P_DECAY | P_RELEASE => "s".into(),
                P_LFO_RATE => "Hz".into(),
                _ => "".into(),
            },
        })
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        if let Some(p) = self.params.get_mut(index) {
            *p = phosphor_plugin::clamp_parameter(value);
        }
        if index == P_PATCH { self.sync_params_from_patch(); }
    }

    fn reset(&mut self) {
        // `kill_all` empties the chorus lines too.
        self.kill_all();
        self.voice_counter = 0;
        self.bender.centre();
    }
}
