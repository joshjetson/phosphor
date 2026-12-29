//! The vocoder, wearing the insert layer's trait.
//!
//! The adapter and nothing else, as the others are:
//! [`phosphor_dsp::fx::vocoder::Vocoder`] is the engine, the trait lives in
//! `phosphor-core`, and this crate is where the two meet. It listens to its
//! slot's key — the voice on a synth track, the carrier on the mic's own
//! — and publishes each band's level to a [`BandMeter`] for its face, the
//! ballistics worked out here on the audio thread.
//!
//! The controls are the engine's (see `phosphor_dsp::fx::vocoder::params`);
//! the session stores them in their natural units.

use std::sync::Arc;

use phosphor_core::fx::{BandBlock, BandFlags, BandMeter, Effect, FxContext, FxParamInfo};
use phosphor_core::project::TrackKind;
use phosphor_dsp::fx::vocoder::{Carrier, Role, Vocoder as Core, PARAM_CARRIER, PARAM_COUNT, PARAM_VOICE};

/// The controls a new vocoder on a track of `kind` starts at, beyond its
/// defaults: on an audio track — a mic's — the voice is the track, and the
/// robot talks with no keys at all; on a synth's track the voice is the
/// key, the defaults.
#[must_use]
pub fn roles_for(kind: TrackKind) -> Vec<(usize, f32)> {
    let place = |role: Role| Role::ALL.iter().position(|&r| r == role).unwrap_or(0) as f32;
    match kind {
        TrackKind::Audio => vec![
            (PARAM_VOICE, place(Role::Track)),
            (PARAM_CARRIER, Carrier::ALL.iter().position(|&c| c == Carrier::Robot).unwrap_or(0) as f32),
        ],
        _ => Vec::new(),
    }
}

/// What a vocoder offered to a group, a return or the master is told: none
/// of them can take a voice from a key, so one there would only ever pass
/// its sound on dry.
pub const REFUSED: &str = "vocoder goes on a synth or a mic track";

/// Why `fx_type` cannot go on `track`, when it is a vocoder and the strip
/// takes no key. Asked by every road an effect reaches a strip by: the
/// menu, a paste of one, a paste of a chain.
#[must_use]
pub fn refused_on(track: &crate::state::TrackState, fx_type: crate::state::FxType) -> Option<&'static str> {
    (fx_type == crate::state::FxType::Vocoder && !crate::sidechain::keys(track)).then_some(REFUSED)
}

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A vocoder in an insert slot, and the meter its face reads.
pub struct Vocoder {
    core: Core,
    meter: Arc<BandMeter>,
}

impl Vocoder {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Vocoder`] answers `key()` with.
    pub const NAME: &'static str = "vocoder";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), meter: Arc::new(BandMeter::new()) }
    }
}

impl Default for Vocoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Vocoder {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved vocoder
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.meter.reset();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        let frames = left.len().min(right.len());
        self.core.process(left, right, ctx.key);
        let r = self.core.take_readings();
        let block = BandBlock {
            level: &r.level[..r.bands],
            carrier: &r.carrier[..r.bands],
            unvoiced: r.unvoiced,
            flags: BandFlags { engaged: r.engaged, holding: r.holding, held_nothing: r.held_nothing },
            pitch: r.pitch,
        };
        self.meter.publish(&block, frames, ctx.sample_rate);
    }

    fn reset(&mut self) {
        self.core.reset();
        self.meter.reset();
    }

    /// The voice, or the carrier, is the slot's key.
    fn wants_key(&self) -> bool {
        true
    }

    fn band_meter(&self) -> Option<Arc<BandMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Vocoder, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;

    #[test]
    fn it_is_registered_under_its_own_name() {
        assert_eq!(Vocoder::NAME, FxType::Vocoder.key());
        let fx = Vocoder::new();
        assert!(fx.wants_key(), "a vocoder with no key has no voice");
        assert_eq!(fx.latency(), 0, "a filter-bank vocoder reports no delay");
        assert!(fx.band_meter().is_some());
        assert_eq!(fx.parameter_count(), PARAM_COUNT);
    }

    /// With no key a vocoder on a synth hands the synth on untouched; with
    /// one it vocodes, and its meter lights.
    #[test]
    fn it_needs_its_key() {
        let mut fx = Vocoder::new();
        fx.init(48_000.0, 512);
        let synth: Vec<f32> = (0..512).map(|i| ((i as f32) * 0.05).sin() * 0.2).collect();
        let (mut l, mut r) = (synth.clone(), synth.clone());
        fx.process(&mut l, &mut r, &FxContext::bare(48_000.0));
        assert_eq!(l, synth, "a vocoder with no voice changed the synth");
        assert!(!fx.band_meter().unwrap().flags().engaged);
        let voice: Vec<f32> = (0..512).map(|i| ((i as f32) * 0.09).sin() * 0.3).collect();
        for _ in 0..8 {
            let (mut l, mut r) = (synth.clone(), synth.clone());
            fx.process(&mut l, &mut r, &FxContext { key: Some((&voice, &voice)), ..FxContext::bare(48_000.0) });
        }
        let meter = fx.band_meter().unwrap();
        assert!(meter.flags().engaged);
        assert!((0..meter.bands()).any(|b| meter.band(b).0 > -60.0), "the bands never lit");
    }
}
