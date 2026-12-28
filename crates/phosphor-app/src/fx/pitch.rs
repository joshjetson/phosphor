//! Pitch Shifter 1, wearing the insert layer's trait.
//!
//! The adapter and nothing else, for the reason the others give:
//! [`phosphor_dsp::fx::pitch::PitchShifter`] is the shifter, the trait
//! lives in `phosphor-core`, and this crate is where the two meet.
//!
//! It is the one built-in that delays its sound, so it is also the one
//! that reports a latency and takes its own bypass (see
//! [`Effect::bypass_inside`]): switched off it keeps its delay, so a track
//! never jumps in time and the mix is never re-planned for a bypass.
//!
//! | index | control | unit | travel |
//! |---|---|---|---|
//! | 0 | `sound` | — | a place in `SOUNDS` |
//! | 1 | `mode` | — | tape, harmonizer, clean |
//! | 2 | `semi` | st | −12 .. +12 |
//! | 3 | `cents` | c | −100 .. +100 |
//! | 4 | `glide` | ms | 15 .. 2000 |
//! | 5 | `formnt` | — | 0 follow, 1 keep (clean only) |
//! | 6 | `feedbk` | % | 0 .. 95 (harmonizer only) |
//! | 7 | `delay` | ms | 0 .. 100 (harmonizer only) |
//! | 8 | `detune` | c | 0 .. 50 (harmonizer only) |
//! | 9 | `mix` | % | 0 .. 100 |

use std::sync::Arc;

use phosphor_core::fx::{Effect, FxContext, FxParamInfo, GrMeter};
use phosphor_dsp::fx::pitch::{PitchShifter as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A pitch shifter in an insert slot, and the meter its panel reads the
/// gliding pitch from.
pub struct PitchShifter {
    core: Core,
    meter: Arc<GrMeter>,
}

impl PitchShifter {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::PitchShifter`] answers `key()` with.
    pub const NAME: &'static str = "pitch-shifter-1";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), meter: Arc::new(GrMeter::new()) }
    }
}

impl Default for PitchShifter {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for PitchShifter {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved shifter
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.meter.reset();
    }

    /// The pitch the glide has reached goes out through the meter's
    /// position, in semitones, a store each block: the panel's strip draws
    /// where the pitch is on its way.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], _ctx: &FxContext<'_>) {
        self.core.process(left, right);
        self.meter.publish_position(self.core.shift_now() as f32);
    }

    fn reset(&mut self) {
        self.core.reset();
        self.meter.reset();
    }

    fn gr_meter(&self) -> Option<Arc<GrMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::PitchShifter, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }

    /// The current mode's delay: constant within a mode, worked out from
    /// the settings alone, and the same number [`super::latency_of`] gives
    /// the mixer without asking this thread.
    fn latency(&self) -> usize {
        self.core.latency()
    }

    fn bypass_inside(&mut self, bypassed: bool) -> bool {
        self.core.set_bypassed(bypassed);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::FxType;
    use phosphor_dsp::fx::pitch::{default_natural_params, recall, Mode, PARAM_MODE, SOUNDS};

    fn installed(rate: f64) -> PitchShifter {
        let mut fx = PitchShifter::new();
        fx.init(rate, 512);
        fx
    }

    /// The name is the session's key; if the two ever differ a saved chain
    /// loads as nothing.
    #[test]
    fn the_name_is_the_session_key() {
        assert_eq!(PitchShifter::new().name(), PitchShifter::NAME);
        assert_eq!(PitchShifter::NAME, FxType::PitchShifter.key());
    }

    /// The controls are the shifter's own, in its order, with its defaults,
    /// and it wants no key.
    #[test]
    fn it_declares_the_shifters_own_controls() {
        let fx = installed(44_100.0);
        assert_eq!(fx.parameter_count(), PARAM_COUNT);
        assert!(fx.parameter_info(PARAM_COUNT).is_none());
        assert!(!fx.wants_key());
        for (index, &default) in default_natural_params().iter().enumerate() {
            let info = fx.parameter_info(index).expect("a control at every index");
            assert_eq!((fx.get_parameter(index), info.default), (default, default), "index {index}");
        }
    }

    /// **The latency the mixer plans from is the latency the effect
    /// reports**, for every mode at every common rate: the planner reads
    /// the settings and never asks the audio thread.
    #[test]
    fn the_planned_latency_is_the_reported_one() {
        for rate in [44_100u32, 48_000, 96_000] {
            for (index, _) in Mode::ALL.iter().enumerate() {
                let mut fx = installed(f64::from(rate));
                fx.set_parameter(PARAM_MODE, index as f32);
                let params = super::super::params_of(&fx);
                assert_eq!(super::super::latency_of(FxType::PitchShifter, &params, rate), fx.latency(), "mode {index} at {rate}");
                assert!(fx.latency() > 0);
            }
        }
    }

    /// The bypass the shifter takes is the mixer's own length of fade.
    #[test]
    fn its_bypass_is_the_mixers_length() {
        assert_eq!(phosphor_dsp::fx::pitch::BYPASS_SECONDS as f32, phosphor_core::fx::BYPASS_FADE_SECONDS);
        assert!(PitchShifter::new().bypass_inside(true), "it takes its own bypass");
    }

    /// **A shifted track stays in time with the song.** Two copies of one
    /// synth part, one through a pitch shifter at no shift, panned apart:
    /// the mixer holds the plain one back by the shifter's delay, so the
    /// two sides line up on the same sample — and bypassed, the shifter
    /// keeps its delay, so they still do.
    #[test]
    fn a_shifted_track_lines_up_with_its_twin() {
        use crate::render::{render, Progress, Song, Span};
        use crate::state::{initial_tracks, Clip, FxInstance, InstrumentType, TrackState};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::project::TrackKind;
        use phosphor_core::tempo_map::TempoMap;
        use std::sync::Arc;

        const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;
        let lag = |bypass: bool| {
            let mut shifted = TrackState::new("shifted", 0, false, TrackKind::Instrument, Vec::new());
            shifted.mixer_id = Some(0);
            shifted.instrument_type = Some(InstrumentType::Synth);
            shifted.synth_params = crate::preset::defaults(InstrumentType::Synth);
            let notes = [48u8, 55, 64].iter().map(|&n| NoteSnapshot::new(n, 100, 0, 480)).collect();
            shifted.clips = vec![Clip::of_notes(0, BAR, notes)];
            let mut plain = shifted.clone();
            let mut pitch = FxInstance::new(FxType::PitchShifter, super::super::default_params(FxType::PitchShifter));
            pitch.bypass = bypass;
            shifted.fx_chain = vec![pitch];
            shifted.pan = -1.0;
            (plain.name, plain.mixer_id, plain.pan) = ("plain".into(), Some(1), 1.0);
            let mut tracks = vec![shifted, plain];
            tracks.extend(initial_tracks());
            let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
            let mut out = Vec::new();
            render(&song, Span { start: 0, end: BAR, tail: false }, 48_000, 1, &Progress::default(), |b| {
                out.extend_from_slice(b);
                Ok(())
            })
            .expect("the render finishes");
            let (left, right): (Vec<f32>, Vec<f32>) = out.chunks(2).map(|f| (f[0], f[1])).unzip();
            let correlation = |lag: i64| -> f64 {
                (2_000..left.len() - 2_000).map(|i| f64::from(left[i]) * f64::from(right[(i as i64 + lag) as usize])).sum()
            };
            let best = (-64..=64).max_by(|&a, &b| correlation(a).total_cmp(&correlation(b))).unwrap();
            let energy: f64 = right.iter().map(|v| f64::from(*v).powi(2)).sum();
            assert!(energy > 1.0, "the render is silent");
            best
        };
        assert_eq!(lag(false), 0, "the shifted side is out of time with its twin");
        assert_eq!(lag(true), 0, "bypassed, the shifted side moved in time");
    }

    /// Every sound written back in index order restores the instance, which
    /// is the session load path.
    #[test]
    fn every_sound_round_trips_in_index_order() {
        for index in 0..SOUNDS.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = PitchShifter::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(44_100.0, 512);
            let read_back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, read_back, "sound {index}");
        }
    }
}
