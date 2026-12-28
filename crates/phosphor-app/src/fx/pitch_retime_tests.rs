//! A pitch shifter's mode changed while the song plays, in the real mixer:
//! the track through it and the tracks held back for it move to the new
//! delay together, in the same block and over the same crossing, so the mix
//! never comes apart, never falls silent and never clicks.

use std::sync::Arc;

use phosphor_core::fx::FxTarget;
use phosphor_core::mixer::{Compensation, Latencies, MixerCommand, TrackLatency};
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_dsp::fx::pitch::{mode_latency, most_latency, Mode, PARAM_MODE};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::render::Engine;
use crate::state::FxType;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
/// Blocks before the change: long enough for every mode to have settled.
const BEFORE: usize = 375;
const AFTER: usize = 375;

/// What a test instrument plays: the same noise on every track, a sign
/// apart, or a steady tone. The noise is dark — under a few hundred hertz —
/// where the shifter's 2× filters are a plain delay, so a track through it
/// at no shift cancels against the same track held back.
#[derive(Clone, Copy)]
enum Source {
    Noise(f32),
    Tone,
}

/// An instrument playing its source from its own first sample, so two of
/// them play the same samples at the same frames.
struct Player {
    source: Source,
    frame: u64,
    /// The two one-pole filters darkening the noise.
    dark: [f32; 2],
}

impl Plugin for Player {
    fn info(&self) -> PluginInfo {
        PluginInfo { name: "player".into(), version: String::new(), author: String::new(), category: PluginCategory::Instrument }
    }
    fn init(&mut self, _: f64, _: usize) {}
    fn process(&mut self, _: &[&[f32]], outputs: &mut [&mut [f32]], _: &[MidiEvent]) {
        let frames = outputs.first().map_or(0, |o| o.len());
        for i in 0..frames {
            let n = self.frame + i as u64;
            let value = match self.source {
                Source::Noise(sign) => {
                    let hashed = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407) >> 40;
                    let white = hashed as f32 / (1u64 << 24) as f32 - 0.5;
                    self.dark[0] += 0.04 * (white - self.dark[0]);
                    self.dark[1] += 0.04 * (self.dark[0] - self.dark[1]);
                    sign * self.dark[1] * 4.0
                }
                Source::Tone => (0.25 * (std::f64::consts::TAU * 440.0 * n as f64 / f64::from(RATE)).sin()) as f32,
            };
            for out in outputs.iter_mut() {
                out[i] = value;
            }
        }
        self.frame += frames as u64;
    }
    fn parameter_count(&self) -> usize {
        0
    }
    fn parameter_info(&self, _: usize) -> Option<ParameterInfo> {
        None
    }
    fn get_parameter(&self, _: usize) -> f32 {
        0.0
    }
    fn set_parameter(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
}

/// The plan with track 0's pitch shifter in `mode` and track 1 plain, its
/// lines told to wait what the shifter waits, as the panel sends it.
fn plan(mode: Mode) -> Box<Compensation> {
    let rate = f64::from(RATE);
    let latencies = Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: mode_latency(mode, rate) }, TrackLatency { track_id: 1, frames: 0 }],
        reach: most_latency(rate),
        ..Latencies::default()
    };
    let mut plan = Box::new(Compensation::plan(&latencies));
    plan.wait = wait(mode);
    plan
}

/// Frames a change into `mode` waits before it crosses.
fn wait(mode: Mode) -> usize {
    let mut params = crate::fx::default_params(FxType::PitchShifter);
    params[PARAM_MODE] = mode_value(mode);
    crate::fx::change_wait(FxType::PitchShifter, &params, RATE)
}

fn mode_value(mode: Mode) -> f32 {
    Mode::ALL.iter().position(|&m| m == mode).unwrap() as f32
}

/// Track 0 plays `through` into a pitch shifter at no shift in `from`,
/// track 1 plays `beside`; the mode turns to `to` after [`BEFORE`] blocks,
/// with its plan, as the panel sends it — or, `apart`, the plan a block
/// after the mode. The master's left side, mono.
fn render(through: Source, beside: Source, from: Mode, to: Mode) -> Vec<f32> {
    render_sent(through, beside, (from, to), false)
}

fn render_sent(through: Source, beside: Source, (from, to): (Mode, Mode), apart: bool) -> Vec<f32> {
    let mut engine = Engine::offline(RATE, BLOCK, 120.0, 1);
    engine.without_limiter();
    for (id, source) in [(0, through), (1, beside)] {
        engine.send(MixerCommand::AddTrack { kind: TrackKind::Instrument, handle: Arc::new(TrackHandle::new(id, TrackKind::Instrument)) });
        engine.send(MixerCommand::SetInstrument { track_id: id, instrument: Box::new(Player { source, frame: 0, dark: [0.0; 2] }) });
    }
    let target = FxTarget::Track(0);
    let shifter = crate::fx::build(FxType::PitchShifter).expect("the pitch shifter is built");
    engine.send(MixerCommand::AddFx { target, slot: 0, effect: shifter });
    engine.send(MixerCommand::SetFxParam { target, slot: 0, param: PARAM_MODE, value: mode_value(from) });
    engine.send(MixerCommand::SetCompensation(plan(from)));
    engine.apply_pending();
    let mut out = Vec::with_capacity((BEFORE + AFTER) * BLOCK);
    for block in 0..BEFORE + AFTER {
        let value = mode_value(to);
        match (block - BEFORE.min(block), apart) {
            _ if block < BEFORE => {}
            (0, false) => engine.send(MixerCommand::SetFxParamRetimed { target, slot: 0, param: PARAM_MODE, value, plan: plan(to) }),
            (0, true) => engine.send(MixerCommand::SetFxParam { target, slot: 0, param: PARAM_MODE, value }),
            (1, true) => engine.send(MixerCommand::SetCompensation(plan(to))),
            _ => {}
        }
        out.extend(engine.block(BLOCK, &[]).chunks(2).map(|frame| frame[0]));
    }
    out
}

/// RMS over each 5 ms of `y[from..to]`: the loudest and the quietest.
fn windows(y: &[f32], from: usize, to: usize) -> (f64, f64) {
    y[from..to].chunks(240).fold((0.0, f64::INFINITY), |(most, least), w| {
        let rms = (w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / w.len() as f64).sqrt();
        (most.max(rms), least.min(rms))
    })
}

const SWITCH: usize = BEFORE * BLOCK;

/// **The mix moves as one**: the same noise on two tracks, one through the
/// shifter at no shift and turned upside down, the other held back for it.
/// They cancel — and go on cancelling through the change of mode and after
/// it, because the shifter and the line holding the other track back cross
/// to the new delay in the same block over the same 20 ms. Had either moved
/// a block before the other, what is left would be the whole noise.
#[test]
fn a_change_of_mode_moves_the_whole_mix_together() {
    let (level, _) = windows(&render(Source::Noise(0.0), Source::Noise(1.0), Mode::Tape, Mode::Tape), SWITCH / 2, SWITCH);
    // What is left steadily is the 2× filters' own few hundredths of the
    // noise: −34 dB. Through a change it stays within −26 dB.
    let within = 0.05;
    for (from, to) in [(Mode::Tape, Mode::Harmonizer), (Mode::Harmonizer, Mode::Tape), (Mode::Tape, Mode::Clean), (Mode::Clean, Mode::Tape)] {
        let y = render(Source::Noise(-1.0), Source::Noise(1.0), from, to);
        let (steady, _) = windows(&y, SWITCH / 2, SWITCH);
        let (left, _) = windows(&y, SWITCH - 4_800, y.len());
        let db = |v: f64| 20.0 * (v / level).log10();
        println!("{from:?} to {to:?}: {:.1} dB left steadily, at most {:.1} dB through the change", db(steady), db(left));
        assert!(left <= within * level, "{from:?} to {to:?}: {left:.4} left of {level:.4}");
        // The same change with the plan a block behind the mode: the two
        // tracks part for a block, and what is left is plainly heard.
        let apart = render_sent(Source::Noise(-1.0), Source::Noise(1.0), (from, to), true);
        let (parted, _) = windows(&apart, SWITCH - 4_800, apart.len());
        println!("{from:?} to {to:?}, the plan a block late: {:.1} dB left", db(parted));
        assert!(parted >= 4.0 * left, "{from:?} to {to:?}: a plan a block late left only {parted:.4}");
    }
}

/// **No gap, no click on the other tracks**: a tone on a track held back
/// for a shifter, the shifter's own track silent. Through every change of
/// mode the tone never steps further from one sample to the next than it
/// does steadily (give or take a tenth), and never drops below 40% of its
/// level — a tone crossed against itself a moment earlier dips where the
/// two are out of step, as any crossfade of one sound with itself does,
/// and comes straight back.
#[test]
fn the_tracks_held_back_move_without_a_gap_or_a_click() {
    for (from, to) in [(Mode::Tape, Mode::Clean), (Mode::Clean, Mode::Tape), (Mode::Tape, Mode::Harmonizer), (Mode::Harmonizer, Mode::Clean)] {
        let y = render(Source::Noise(0.0), Source::Tone, from, to);
        let step = |a: usize, b: usize| y[a..b].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        // Into clean the crossing comes once clean has primed.
        let over = SWITCH + wait(to) + BLOCK + 2 * 960;
        let (steady, crossing) = (step(SWITCH / 2, SWITCH), step(SWITCH - BLOCK, over));
        let (level, _) = windows(&y, SWITCH / 2, SWITCH);
        let (_, quietest) = windows(&y, SWITCH, over);
        println!("{from:?} to {to:?}: largest step {crossing:.4} against {steady:.4}, quietest {:.0}%", 100.0 * quietest / level);
        assert!(crossing <= 1.1 * steady, "{from:?} to {to:?}: a step of {crossing:.4} against the tone's {steady:.4}");
        assert!(quietest >= 0.4 * level, "{from:?} to {to:?}: the tone fell to {quietest:.4} of {level:.4}");
    }
}
