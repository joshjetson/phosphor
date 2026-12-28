//! The limiter, wearing the insert layer's trait.
//!
//! The adapter and nothing else, for the reason the others give:
//! [`phosphor_dsp::fx::limiter::Limiter`] is the limiter, the trait lives
//! in `phosphor-core`, and this crate is where the two meet. It owns the
//! gain-reduction meter's ballistics, as the compressor does, so the two
//! draw through the same widget from the same two atomics.
//!
//! It delays its sound — by one constant at every setting — so it reports
//! a latency and takes its own bypass (see [`Effect::bypass_inside`]):
//! switched off it keeps its delay, so a track never jumps in time and the
//! mix is never re-planned for a bypass.
//!
//! | index | control | unit | travel |
//! |---|---|---|---|
//! | 0 | `style` | — | clean, punch, loud, glue |
//! | 1 | `gain` | dB | 0 .. +24 |
//! | 2 | `ceil` | dBTP | −30 .. 0 |
//! | 3 | `release` | ms | 10 .. 1000 |
//! | 4 | `clip` | dB | 0 .. 6 |

use std::sync::Arc;

use phosphor_core::fx::{Effect, FxContext, FxParamInfo, GrBallistics, GrMeter};
use phosphor_dsp::fx::limiter::{Limiter as Core, PARAM_COUNT};

/// The rate it is built at before the mixer installs it at the device's.
const DESIGN_RATE: f64 = 48_000.0;

/// A limiter in an insert slot, and the meter its panel reads the
/// reduction from.
pub struct Limiter {
    core: Core,
    ballistics: GrBallistics,
    meter: Arc<GrMeter>,
}

impl Limiter {
    /// The stable name a session stores this under, and the same string
    /// [`crate::state::FxType::Limiter`] answers `key()` with.
    pub const NAME: &'static str = "limiter";

    #[must_use]
    pub fn new() -> Self {
        Self { core: Core::new(DESIGN_RATE), ballistics: GrBallistics::new(), meter: Arc::new(GrMeter::new()) }
    }
}

impl Default for Limiter {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Limiter {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    /// `snap` after the rate, as the others do: a loaded session's controls
    /// are glide targets, and the first block should be the saved limiter
    /// rather than the factory one gliding towards it.
    fn init(&mut self, sample_rate: f64, _max_buffer_size: usize) {
        self.core.set_sample_rate(sample_rate);
        self.core.snap();
        self.core.reset();
        self.ballistics.reset();
        self.meter.reset();
    }

    /// The reduction goes out through the meter every block, silent ones
    /// included, because the meter's release is a time.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], ctx: &FxContext<'_>) {
        let frames = left.len().min(right.len());
        // What the panel asks the speakers for: never a control, so never
        // saved, and a render's limiter is built fresh with it off.
        self.core.set_monitor(self.meter.monitor());
        self.core.process(left, right);
        self.ballistics.publish(&self.meter, self.core.block_min_gain(), frames, ctx.sample_rate);
    }

    fn reset(&mut self) {
        self.core.reset();
        self.ballistics.reset();
        self.meter.reset();
    }

    fn gr_meter(&self) -> Option<Arc<GrMeter>> {
        Some(Arc::clone(&self.meter))
    }

    fn parameter_count(&self) -> usize {
        PARAM_COUNT
    }

    fn parameter_info(&self, index: usize) -> Option<FxParamInfo> {
        super::param_info(crate::state::FxType::Limiter, index)
    }

    fn get_parameter(&self, index: usize) -> f32 {
        self.core.param_natural(index)
    }

    fn set_parameter(&mut self, index: usize, value: f32) {
        self.core.set_param_natural(index, value);
    }

    /// The same at every setting, worked out from the rate alone, and the
    /// same number [`super::latency_of`] gives the mixer without asking
    /// this thread.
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
    use phosphor_dsp::fx::limiter::{default_natural_params, recall, BYPASS_SECONDS, SAFETY_LINE, STYLES};

    fn installed(rate: f64) -> Limiter {
        let mut fx = Limiter::new();
        fx.init(rate, 512);
        fx
    }

    /// The name is the session's key; if the two ever differ a saved chain
    /// loads as nothing.
    #[test]
    fn the_name_is_the_session_key() {
        assert_eq!(Limiter::new().name(), Limiter::NAME);
        assert_eq!(Limiter::NAME, FxType::Limiter.key());
    }

    /// The controls are the limiter's own, in its order, with its defaults,
    /// and it wants no key.
    #[test]
    fn it_declares_the_limiters_own_controls() {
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
    /// reports**, in every style at every common rate — and it is the same
    /// for all of them, so a style change never re-plans.
    #[test]
    fn the_planned_latency_is_the_reported_one() {
        for rate in [44_100u32, 48_000, 96_000] {
            let mut seen = None;
            for style in 0..STYLES.len() {
                let mut fx = installed(f64::from(rate));
                fx.set_parameter(0, style as f32);
                let params = super::super::params_of(&fx);
                let planned = super::super::latency_of(FxType::Limiter, &params, rate);
                assert_eq!(planned, fx.latency(), "style {style} at {rate}");
                assert_eq!(super::super::reach_of(FxType::Limiter, rate), planned, "nothing moves it");
                assert_eq!(*seen.get_or_insert(planned), planned);
            }
        }
    }

    /// The bypass the limiter takes is the mixer's own length of fade, and
    /// its line under −1 dB is the safety limiter's own.
    #[test]
    fn its_constants_are_the_engines() {
        assert_eq!(BYPASS_SECONDS as f32, phosphor_core::fx::BYPASS_FADE_SECONDS);
        assert_eq!(SAFETY_LINE, phosphor_core::mixer::SAFETY_CEILING);
        assert!(Limiter::new().bypass_inside(true), "it takes its own bypass");
    }

    /// **The meter shows what the limiter takes off**: nothing under the
    /// line, and the reduction over it.
    #[test]
    fn the_meter_shows_the_reduction() {
        let mut fx = installed(48_000.0);
        let meter = fx.gr_meter().expect("a meter");
        let ctx = FxContext::bare(48_000.0);
        let (mut l, mut r) = (vec![0.1f32; 4_800], vec![0.1f32; 4_800]);
        fx.process(&mut l, &mut r, &ctx);
        assert_eq!(meter.current_db(), 0.0);
        for _ in 0..10 {
            let (mut l, mut r) = (vec![3.0f32; 4_800], vec![-3.0f32; 4_800]);
            fx.process(&mut l, &mut r, &ctx);
        }
        let shown = meter.current_db();
        assert!((shown - (20.0 * (0.891f32 / 3.0).log10())).abs() < 0.2, "the meter read {shown} dB");
    }

    /// **A limited track stays in time with the song.** Two copies of one
    /// synth part, one through a limiter that is not limiting, panned apart:
    /// the mixer holds the plain one back by the limiter's delay, so the two
    /// sides are the same samples — and bypassed, the limiter keeps its
    /// delay, so they still are. On the master its delay is the mix's own,
    /// which the click is held back by.
    #[test]
    fn a_limited_track_lines_up_with_its_twin() {
        use crate::render::{render, Progress, Song, Span};
        use crate::state::{initial_tracks, Clip, FxInstance, InstrumentType, TrackState};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::project::TrackKind;
        use phosphor_core::tempo_map::TempoMap;
        use std::sync::Arc;

        const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;
        let sides = |bypass: bool| {
            let mut limited = TrackState::new("limited", 0, false, TrackKind::Instrument, Vec::new());
            limited.mixer_id = Some(0);
            limited.instrument_type = Some(InstrumentType::Synth);
            limited.synth_params = crate::preset::defaults(InstrumentType::Synth);
            limited.volume = 0.25;
            let notes = [48u8, 55, 64].iter().map(|&n| NoteSnapshot::new(n, 90, 0, 480)).collect();
            limited.clips = vec![Clip::of_notes(0, BAR, notes)];
            let mut plain = limited.clone();
            let mut lim = FxInstance::new(FxType::Limiter, super::super::default_params(FxType::Limiter));
            lim.bypass = bypass;
            limited.fx_chain = vec![lim];
            limited.pan = -1.0;
            (plain.name, plain.mixer_id, plain.pan) = ("plain".into(), Some(1), 1.0);
            let mut tracks = vec![limited, plain];
            tracks.extend(initial_tracks());
            let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
            let mut out = Vec::new();
            render(&song, Span { start: 0, end: BAR, tail: false }, 48_000, 1, &Progress::default(), |b| {
                out.extend_from_slice(b);
                Ok(())
            })
            .expect("the render finishes");
            let (left, right): (Vec<f32>, Vec<f32>) = out.chunks(2).map(|f| (f[0], f[1])).unzip();
            (left, right)
        };
        for bypass in [false, true] {
            let (left, right) = sides(bypass);
            let energy: f64 = right.iter().map(|v| f64::from(*v).powi(2)).sum();
            assert!(energy > 0.1, "the render is silent");
            let peak = left.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak < 0.89, "the part is meant to stay under the line, peaked {peak}");
            assert_eq!(left, right, "bypassed {bypass}: the limited side is not its twin to the sample");
        }

        let mut master = TrackState::new("master", 0, false, TrackKind::Master, Vec::new());
        master.mixer_id = Some(9);
        master.fx_chain = vec![FxInstance::new(FxType::Limiter, super::super::default_params(FxType::Limiter))];
        let late = crate::plugins::latency::of_mirror(&[master], &TempoMap::constant(12_000), &phosphor_core::chord_map::ChordMap::EMPTY, 48_000);
        assert_eq!(late.master, phosphor_dsp::fx::limiter::latency(48_000.0), "the master's delay is the limiter's");
    }

    /// **Listening never reaches a file.** An export made while the live
    /// limiter is playing only what it takes away (its meter's monitor on
    /// delta, the panel watching) is the same file, to the bit, as one made
    /// with no listening at all: a render builds its limiter afresh.
    #[test]
    fn listening_never_reaches_an_export() {
        use crate::render::{render, Progress, Song, Span};
        use crate::state::{initial_tracks, Clip, FxInstance, InstrumentType, TrackState};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::project::TrackKind;
        use phosphor_core::tempo_map::TempoMap;
        use phosphor_dsp::fx::limiter::{LISTEN_DELTA, LISTEN_WATCHED, PARAM_GAIN};

        const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;
        let export = |listening: bool| {
            let mut track = TrackState::new("loud", 0, false, TrackKind::Instrument, Vec::new());
            track.mixer_id = Some(0);
            track.instrument_type = Some(InstrumentType::Synth);
            track.synth_params = crate::preset::defaults(InstrumentType::Synth);
            let notes = [48u8, 55, 64].iter().map(|&n| NoteSnapshot::new(n, 120, 0, 480)).collect();
            track.clips = vec![Clip::of_notes(0, BAR, notes)];
            let mut params = super::super::default_params(FxType::Limiter);
            params[PARAM_GAIN] = 12.0;
            let mut lim = FxInstance::new(FxType::Limiter, params);
            if listening {
                let meter = Arc::new(GrMeter::new());
                meter.set_monitor(LISTEN_DELTA | LISTEN_WATCHED);
                lim.gr = Some(meter);
            }
            track.fx_chain = vec![lim];
            let mut tracks = vec![track];
            tracks.extend(initial_tracks());
            let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
            let mut out = Vec::new();
            render(&song, Span { start: 0, end: BAR, tail: false }, 48_000, 1, &Progress::default(), |b| {
                out.extend_from_slice(b);
                Ok(())
            })
            .expect("the render finishes");
            out
        };
        let plain = export(false);
        assert!(plain.iter().any(|v| v.abs() > 0.05), "the export is too quiet to tell");
        assert_eq!(export(true), plain, "listening reached the export");
    }

    /// **On the master at −1 dB, the safety limiter never acts.** A loud
    /// part pushed 12 dB into a master limiter at its default renders the
    /// same, to the bit, with the safety limiter behind it and without: it
    /// never had a sample to touch. At −0.3 dB the two differ — the mix is
    /// limited twice, which is what the panel warns of.
    #[test]
    fn the_safety_limiter_stays_idle_behind_a_master_limiter() {
        use crate::render::{render, render_unlimited, Progress, Song, Span};
        use crate::state::{initial_tracks, Clip, FxInstance, InstrumentType, TrackState};
        use phosphor_core::clip::NoteSnapshot;
        use phosphor_core::project::TrackKind;
        use phosphor_core::tempo_map::TempoMap;
        use phosphor_dsp::fx::limiter::{PARAM_CEILING, PARAM_GAIN};

        const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;
        let both = |ceiling: f32| {
            let mut track = TrackState::new("loud", 0, false, TrackKind::Instrument, Vec::new());
            track.mixer_id = Some(0);
            track.instrument_type = Some(InstrumentType::Synth);
            track.synth_params = crate::preset::defaults(InstrumentType::Synth);
            track.volume = 1.0;
            let notes = [36u8, 48, 55, 64, 67].iter().map(|&n| NoteSnapshot::new(n, 127, 0, 1_900)).collect();
            track.clips = vec![Clip::of_notes(0, BAR, notes)];
            let mut tracks = vec![track];
            tracks.extend(initial_tracks());
            let mut params = super::super::default_params(FxType::Limiter);
            params[PARAM_GAIN] = 12.0;
            params[PARAM_CEILING] = ceiling;
            let master = tracks.iter_mut().find(|t| t.is_master()).expect("a master");
            master.volume = 1.0;
            master.fx_chain = vec![FxInstance::new(FxType::Limiter, params)];
            let song = Song { tracks, tempo: Arc::new(TempoMap::constant(12_000)), chords: Arc::default() };
            let run = |limited: bool| {
                let mut out = Vec::new();
                let sink = |b: &[f32]| {
                    out.extend_from_slice(b);
                    Ok(())
                };
                let span = Span { start: 0, end: BAR, tail: false };
                if limited {
                    render(&song, span, 48_000, 1, &Progress::default(), sink).expect("the render finishes");
                } else {
                    render_unlimited(&song, span, 48_000, 1, &Progress::default(), sink).expect("the render finishes");
                }
                out
            };
            (run(true), run(false))
        };
        let (safe, bare) = both(-1.0);
        let peak = bare.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.85, "the master limiter is not working hard enough to tell: peak {peak}");
        assert_eq!(safe, bare, "the safety limiter touched a master limited at -1 dB");
        let (safe, bare) = both(-0.3);
        assert_ne!(safe, bare, "above -1 dB the safety limiter should act too");
    }

    /// Every style written back in index order restores the instance, which
    /// is the session load path.
    #[test]
    fn every_style_round_trips_in_index_order() {
        for index in 0..STYLES.len() {
            let mut written = default_natural_params().to_vec();
            recall(index, &mut written);
            let mut restored = Limiter::new();
            for (control, &value) in written.iter().enumerate() {
                restored.set_parameter(control, value);
            }
            restored.init(44_100.0, 512);
            let read_back: Vec<f32> = (0..PARAM_COUNT).map(|i| restored.get_parameter(i)).collect();
            assert_eq!(written, read_back, "style {index}");
        }
    }
}
