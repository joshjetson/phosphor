//! The vocoder: a voice shapes a carrier, band by band, live.
//!
//! A channel vocoder in the line of the VP-330, the microKORG, the Moog and
//! Bode's, the Sennheiser VSM 201 and the EMS — a bank of band-pass filters
//! measures the voice, and the same bank shapes the carrier with what it
//! measured — with what each of them did best, and what none of them could:
//!
//! * **No latency**: an IIR filter bank, never an FFT; nothing to report to
//!   delay compensation. Played through a mic, the voice reaches the output
//!   after the bands' own delay, about 5 ms at 1 kHz.
//! * **Followers that are fast and clean** at once: each band's envelope is
//!   the length of its quadrature pair ([`quadrature`]), so there is no
//!   ripple to smooth and articulation costs no buzz.
//! * **Bands that sum flat**: twenty ERB bands ([`layout`]), sixth-order
//!   Butterworth ([`design`]), widened by 1.2 and summed in alternating
//!   polarity ([`bands`]).
//! * **The voice's tone, not the carrier's** (`even`, [`even`]), the
//!   consonants passed above the bank ([`sibilance`]) and hissed into it
//!   ([`unvoiced`]), formant shift by remapping levels ([`formant`]), a
//!   hold, a voice gate and a carrier gate ([`gate`]), carriers of its own
//!   ([`carrier`]), and the Juno-60's ensemble ([`output`]).
//!
//! ```text
//! voice ── voice (gate, consonants, pair) ──┐
//!                                           ├─ banks ─ output ─ L R
//! carrier ─ source (choice, hiss, pair) ────┘
//! ```
//!
//! # Where the signals come from
//!
//! The effect is handed its strip's own sound and its slot's key. Which is
//! the voice is the `voice` control: `key` on a synth track (the singer is
//! the key, the synth the carrier), `track` on the mic's own audio track
//! (the voice is the track; the carrier is the key, or one the vocoder
//! makes). Missing either, it passes its input on untouched — a synth with
//! no singer yet plays dry — and fades in over 10 ms when both are there.
//! Turning `voice` fades out, swaps, and fades back in.
//!
//! # What it keeps from the rest of the house
//!
//! All per-sample band work is `f32`, structure-of-arrays a band a lane;
//! designs are `f64`, made once a control step of 32 samples counted by the
//! effect itself, so a render cut into any blocks is the same render to the
//! bit. Every buffer is made in [`Vocoder::new`]. The memories are flushed
//! below 1e-20 every step, for targets with no flush-to-zero. Idle — the
//! voice gate shut, nothing held, every level under −120 dB — the synthesis
//! is skipped and rests at exact zero, while the analysis keeps listening
//! for the first syllable. A non-finite sample anywhere resets everything
//! and the block is silence.

mod bank;
mod bands;
mod banks;
mod carrier;
mod design;
mod even;
mod follow;
mod formant;
mod gate;
mod layout;
mod output;
mod params;
mod quadrature;
mod sibilance;
mod sounds;
mod source;
#[cfg(test)]
mod tests;
mod unvoiced;
mod voice;

pub use layout::centres;
pub use params::*;
pub use sounds::{matches_sound, recall, Sound, SOUNDS};

use crate::glide::SMOOTH_SECONDS;
use crate::level::db_to_gain;
use banks::{Banks, FLUSH};
use follow::one_pole;
use output::{voice_gain, Output};
use source::CarrierIn;
use voice::VoiceIn;

/// Samples between control steps.
const STEP: usize = 32;

/// How long the effect takes to come in when it has both its signals, or
/// to go out when it loses one.
const ENGAGE_S: f64 = 0.010;

/// What the panel reads: each band's level as applied since the last read,
/// and the state of the switches the face shows.
#[derive(Debug, Clone, Copy)]
pub struct Readings {
    pub bands: usize,
    pub level: [f32; MAX_BANDS],
    pub carrier: [f32; MAX_BANDS],
    /// The loudest unvoiced reading since the last read, 0 to 1.
    pub unvoiced: f32,
    /// Whether the hold is in, and whether it holds nothing.
    pub holding: bool,
    pub held_nothing: bool,
    /// Whether the effect has both its signals.
    pub engaged: bool,
    /// The pitch a following carrier sings, hertz.
    pub pitch: Option<f32>,
}

impl Readings {
    const EMPTY: Self = Self {
        bands: 0,
        level: [0.0; MAX_BANDS],
        carrier: [0.0; MAX_BANDS],
        unvoiced: 0.0,
        holding: false,
        held_nothing: false,
        engaged: false,
        pitch: None,
    };
}

/// The vocoder.
pub struct Vocoder {
    sample_rate: f64,
    params: [f32; PARAM_COUNT],
    voice: VoiceIn,
    carrier: CarrierIn,
    banks: Banks,
    output: Output,
    smooth_a: f64,
    /// The followers' rise and fall coefficients.
    times: (f32, f32),
    /// The role sounding now, and how far in it is: a new one waits for
    /// the old one's sound to fade to silence.
    role: Role,
    swap: f32,
    engaged: f32,
    engage_step: f32,
    until_step: usize,
    readings: Readings,
}

impl Vocoder {
    /// Build one at a sample rate, with every buffer it will ever need.
    #[must_use]
    pub fn new(sample_rate: f64) -> Self {
        let fs = if sample_rate.is_finite() && sample_rate > 0.0 { sample_rate } else { 48_000.0 };
        let mut vocoder = Self {
            sample_rate: fs,
            params: default_natural_params(),
            voice: VoiceIn::new(fs),
            carrier: CarrierIn::new(fs),
            banks: Banks::new(fs, STEP),
            output: Output::new(fs),
            smooth_a: 1.0,
            times: (1.0, 1.0),
            role: Role::Key,
            swap: 1.0,
            engaged: 0.0,
            engage_step: 1.0,
            until_step: 0,
            readings: Readings::EMPTY,
        };
        vocoder.build(fs);
        vocoder
    }

    /// Redesign for a new rate. Off the audio thread: the pitch detector's
    /// rings are sized for the rate.
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        if sample_rate.is_finite() && sample_rate > 0.0 && (sample_rate - self.sample_rate).abs() >= 1.0 {
            self.build(sample_rate);
        }
    }

    fn build(&mut self, fs: f64) {
        self.sample_rate = fs;
        self.voice = VoiceIn::new(fs);
        self.carrier = CarrierIn::new(fs);
        self.banks = Banks::new(fs, STEP);
        self.output = Output::new(fs);
        self.engage_step = (1.0 / (ENGAGE_S * fs)) as f32;
        self.smooth_a = 1.0 - (-1.0 / (SMOOTH_SECONDS * fs)).exp();
        self.retime();
        self.snap();
        self.reset();
    }

    /// The followers' and gates' times, from the controls.
    fn retime(&mut self) {
        let (fs, p) = (self.sample_rate, &self.params);
        let release = f64::from(p[PARAM_RELEASE_MS]) * 1e-3;
        self.times = (one_pole(f64::from(p[PARAM_ATTACK_MS]) * 1e-3, fs), one_pole(release, fs));
        self.voice.set_threshold(f64::from(p[PARAM_GATE_DB]));
        self.carrier.set_release(release);
    }

    /// Land every glide on its control at once: a session's settings, as
    /// they were saved, from the first sample.
    pub fn snap(&mut self) {
        let p = self.params;
        self.banks.snap(&p);
        self.carrier.snap(carrier_of(&p));
        self.role = role_of(&p);
        self.swap = 1.0;
        self.output.snap_chorus(chorus_of(&p));
        for (smoother, value) in [
            (&mut self.output.mix, f64::from(p[PARAM_MIX]) / 100.0),
            (&mut self.output.out, db_to_gain(f64::from(p[PARAM_OUT_DB]))),
            (&mut self.output.voice, voice_gain(p[PARAM_VOICE_DB])),
            (&mut self.output.sibilance, f64::from(p[PARAM_SIBILANCE]) / 100.0),
            (&mut self.carrier.hiss, f64::from(p[PARAM_HISS]) / 100.0),
            (&mut self.carrier.noise, f64::from(p[PARAM_NOISE]) / 100.0),
        ] {
            smoother.snap(value);
        }
    }

    /// Drop every tail and start the control clock afresh.
    pub fn reset(&mut self) {
        self.rest();
        self.engaged = 0.0;
        self.until_step = 0;
        self.readings = Readings::EMPTY;
    }

    /// Every signal memory to rest, the control clock left running: what
    /// the effect is left in when it loses its voice or its carrier, so
    /// coming back in starts from silence rather than a stale tail.
    fn rest(&mut self) {
        self.voice.reset();
        self.carrier.reset();
        self.banks.reset();
        self.output.reset();
    }

    #[must_use]
    pub fn param_natural(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// Set a control in its own unit. Only writes targets and times: the
    /// bands follow at the next control step.
    pub fn set_param_natural(&mut self, index: usize, value: f32) {
        if index >= PARAM_COUNT {
            return;
        }
        let value = clamp_param(index, value);
        self.params[index] = value;
        let percent = f64::from(value) / 100.0;
        match index {
            PARAM_ATTACK_MS | PARAM_RELEASE_MS | PARAM_GATE_DB => self.retime(),
            PARAM_MIX => self.output.mix.target = percent,
            PARAM_OUT_DB => self.output.out.target = db_to_gain(f64::from(value)),
            PARAM_VOICE_DB => self.output.voice.target = voice_gain(value),
            PARAM_SIBILANCE => self.output.sibilance.target = percent,
            PARAM_HISS => self.carrier.hiss.target = percent,
            PARAM_NOISE => self.carrier.noise.target = percent,
            _ => {}
        }
    }

    /// What the panel reads since it last read, then forget the peaks.
    pub fn take_readings(&mut self) -> Readings {
        let readings = self.readings;
        self.readings.unvoiced = 0.0;
        readings
    }

    /// Whether, with `key` there or not, the effect has both its signals.
    fn has_signals(&self, role: Role, kind: Carrier, key: bool) -> bool {
        match role {
            // The voice is the key; the carrier the track or one of its own.
            Role::Key => key,
            // The voice is the track; the carrier the key or one of its own.
            Role::Track => kind.is_built_in() || key,
        }
    }

    /// One block in place. `left` and `right` are the strip's own sound,
    /// `key` the slot's key, the same length or absent.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], key: Option<(&[f32], &[f32])>) {
        let frames = left.len().min(right.len());
        let p = self.params;
        let (role, kind) = (role_of(&p), carrier_of(&p));
        let key = key.filter(|(l, r)| l.len() >= frames && r.len() >= frames);
        let (note, hold, gated, chorus) = (f64::from(p[PARAM_NOTE]), is_on(&p, PARAM_HOLD), is_on(&p, PARAM_SIB_GATE), chorus_of(&p));
        let mut bad = false;

        for n in 0..frames {
            if self.until_step == 0 {
                let was_idle = self.banks.idle;
                let (top, flush) = self.banks.step(&p, self.voice.shut());
                if self.banks.idle && !was_idle {
                    self.voice.rest_listening();
                    self.carrier.rest_pair();
                }
                self.voice.set_top(top);
                if flush {
                    self.voice.flush_below(f64::from(FLUSH));
                    self.carrier.flush_below(f64::from(FLUSH));
                }
                self.until_step = STEP;
            }
            self.until_step -= 1;

            // A new role fades the old one's sound to silence, swaps, and
            // fades the new one in — never through the dry signal, which is
            // neither.
            if role != self.role {
                self.swap = (self.swap - self.engage_step).max(0.0);
                if self.swap == 0.0 {
                    self.role = role;
                    self.rest();
                }
            } else {
                self.swap = (self.swap + self.engage_step).min(1.0);
            }
            let wanted = self.has_signals(self.role, kind, key.is_some());
            let was = self.engaged;
            self.engaged = if wanted { (was + self.engage_step).min(1.0) } else { (was - self.engage_step).max(0.0) };
            if self.engaged == 0.0 {
                // Fully out: the strip's own sound, untouched.
                if was > 0.0 {
                    self.rest();
                }
                continue;
            }

            let own = (left[n], right[n]);
            let keyed = key.map_or((0.0, 0.0), |(l, r)| (l[n], r[n]));
            let (voice_in, track) = match self.role {
                Role::Key => (keyed, own),
                Role::Track => (own, keyed),
            };
            let idles = self.banks.idle && !hold;
            let voice = self.voice.tick(0.5 * (f64::from(voice_in.0) + f64::from(voice_in.1)), idles);
            let idles = idles && voice.gate == 0.0;
            let carrier = self.carrier.tick((kind, note), track, &voice, (gated, idles), self.smooth_a);
            let wet = self.banks.tick(voice.pair, carrier.pair, voice.gate as f32, self.times, hold);
            let (mut out_l, mut out_r) = self.output.tick(wet, &voice, &carrier, chorus, self.smooth_a);
            if self.swap < 1.0 {
                out_l *= self.swap;
                out_r *= self.swap;
            }
            if self.engaged < 1.0 {
                let e = self.engaged;
                out_l = own.0 + e * (out_l - own.0);
                out_r = own.1 + e * (out_r - own.1);
            }
            bad |= !(out_l.is_finite() && out_r.is_finite());
            left[n] = out_l;
            right[n] = out_r;
            self.readings.unvoiced = self.readings.unvoiced.max(voice.unvoiced as f32);
        }

        if bad {
            self.reset();
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
        }
        let bands = self.banks.readings();
        self.readings = Readings {
            bands: bands.bands,
            level: bands.level,
            carrier: bands.carrier,
            unvoiced: self.readings.unvoiced,
            holding: bands.holding,
            held_nothing: bands.held_nothing,
            engaged: self.has_signals(role, kind, key.is_some()),
            pitch: self.carrier.heard().map(|hz| hz as f32),
        };
    }

    /// Whether the synthesis is idling.
    #[cfg(test)]
    fn idle(&self) -> bool {
        self.banks.idle
    }
}
