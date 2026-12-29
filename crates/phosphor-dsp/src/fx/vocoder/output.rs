//! The way out: the consonants added above the bank, the ensemble, and the
//! mix — vocoded against the dry carrier, the dry voice under it, the
//! makeup over all of it.

use crate::bbd_chorus::BbdChorus;
use crate::glide::Smoother;

use super::params::VOICE_OFF_DB;
use super::source::CarrierSample;
use super::voice::VoiceSample;

/// The dry voice's gain: off at the bottom of its travel.
#[must_use]
pub(super) fn voice_gain(db: f32) -> f64 {
    if db <= VOICE_OFF_DB { 0.0 } else { crate::level::db_to_gain(f64::from(db)) }
}

/// How long the ensemble takes to come in or go out.
const CHORUS_SWITCH_S: f64 = 0.010;

/// The way out, at one rate.
pub(super) struct Output {
    chorus: [BbdChorus; 2],
    /// How far the ensemble is in, which of its two it is, and whether its
    /// lines are running.
    chorus_in: Smoother,
    chorus_step: f64,
    ensemble: usize,
    running: bool,
    pub(super) sibilance: Smoother,
    pub(super) mix: Smoother,
    pub(super) voice: Smoother,
    pub(super) out: Smoother,
    sample_rate: f64,
}

impl Output {
    pub(super) fn new(fs: f64) -> Self {
        Self {
            chorus: [BbdChorus::new(fs), BbdChorus::new(fs)],
            chorus_in: Smoother::default(),
            chorus_step: 1.0 / (CHORUS_SWITCH_S * fs),
            ensemble: 1,
            running: false,
            sibilance: Smoother::default(),
            mix: Smoother::default(),
            voice: Smoother::default(),
            out: Smoother::default(),
            sample_rate: fs,
        }
    }

    /// The ensemble at `chorus` from the first sample, with no fade.
    pub(super) fn snap_chorus(&mut self, chorus: usize) {
        self.chorus_in.snap(if chorus > 0 { 1.0 } else { 0.0 });
        self.ensemble = chorus.max(1);
    }

    pub(super) fn reset(&mut self) {
        for chorus in &mut self.chorus {
            chorus.clear();
        }
        self.running = false;
    }

    /// One sample out from the banks' `wet`, the voice and the carrier;
    /// `chorus` 0 off or the ensemble's 1 or 2.
    #[inline]
    pub(super) fn tick(&mut self, wet: (f32, f32), voice: &VoiceSample, carrier: &CarrierSample, chorus: usize, smooth_a: f64) -> (f32, f32) {
        // The consonants above the bank, gated by the voice and — with
        // `sgate` — by the carrier.
        let consonant = (self.sibilance.advance(smooth_a) * voice.high * voice.gate * carrier.present) as f32;
        let (mut wet_l, mut wet_r) = (wet.0 + consonant, wet.1 + consonant);
        // The Juno-60's ensemble, a line a side so the spread stays where
        // the bands put it; switched in and out over 10 ms, and resting
        // while out.
        if chorus > 0 {
            self.ensemble = chorus;
        }
        self.chorus_in.target = if chorus > 0 { 1.0 } else { 0.0 };
        let amount = self.chorus_in.advance_linear(self.chorus_step) as f32;
        if amount > 0.0 {
            let table = &crate::juno::JUNO_60_CHORUS[self.ensemble - 1];
            let left = self.chorus[0].run(wet_l, table, self.sample_rate).0;
            let right = self.chorus[1].run(wet_r, table, self.sample_rate).1;
            wet_l += amount * (left - wet_l);
            wet_r += amount * (right - wet_r);
        } else if chorus == 0 && self.running {
            self.reset();
        }
        self.running = amount > 0.0;
        let mix = self.mix.advance(smooth_a) as f32;
        let out = self.out.advance(smooth_a) as f32;
        let dry_voice = (self.voice.advance(smooth_a) * voice.raw) as f32;
        let (dry_l, dry_r) = carrier.dry;
        ((mix * wet_l + (1.0 - mix) * dry_l + dry_voice) * out, (mix * wet_r + (1.0 - mix) * dry_r + dry_voice) * out)
    }
}
