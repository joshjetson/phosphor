//! A pitch shifter's mode changed while the song plays, in the real mixer:
//! the track through it and the tracks held back for it move to the new
//! delay together, on the same frame and over the same crossing, so the mix
//! never comes apart, never falls silent and never clicks.

use std::sync::Arc;

use phosphor_core::fx::FxTarget;
use phosphor_core::mixer::{Compensation, Latencies, MixerCommand, Replan, Retime, TrackLatency};
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_dsp::fx::pitch::{mode_latency, most_latency, Mode, PARAM_DETUNE, PARAM_MODE};
use phosphor_plugin::{MidiEvent, ParameterInfo, Plugin, PluginCategory, PluginInfo};

use crate::render::Engine;
use crate::state::FxType;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
/// The tone on the track held back: a G, which across every change of
/// mode the gap's test crosses is nearly in step with itself the two
/// delays apart, so a crossfade of the two dips little and a real gap
/// cannot hide inside the dip the crossfade allows.
const TONE_HZ: f64 = 392.0;

/// What a test instrument plays: the same noise on every track, a sign
/// apart, or a steady tone. The noise is dark — under a few hundred hertz —
/// where the shifter's 2× filters are a plain delay, so a track through it
/// at no shift cancels against the same track held back.
#[derive(Clone, Copy)]
enum Source {
    Noise(f32),
    /// A sine at this many hertz.
    Tone(f64),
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
                Source::Tone(hz) => (0.25 * (std::f64::consts::TAU * hz * n as f64 / f64::from(RATE)).sin()) as f32,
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

/// How late the paths are with track 0's pitch shifter in `mode` and
/// track 1 plain.
fn latencies(mode: Mode) -> Latencies {
    let rate = f64::from(RATE);
    Latencies {
        tracks: vec![TrackLatency { track_id: 0, frames: mode_latency(mode, rate) }, TrackLatency { track_id: 1, frames: 0 }],
        reach: most_latency(rate),
        ..Latencies::default()
    }
}

/// The plan's lines for `mode`, told to wait what the shifter waits.
fn plan(mode: Mode) -> Box<Compensation> {
    let mut plan = Box::new(Compensation::plan(&latencies(mode)));
    plan.wait = wait(mode);
    plan
}

/// The new delays alone for `mode`, as the panel sends them with a turn of
/// the mode.
fn delays(mode: Mode) -> Replan {
    let mut delays = Replan::Delays(Box::new(Retime::of(&latencies(mode))));
    delays.set_wait(wait(mode));
    delays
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

/// How a render is played.
#[derive(Clone, Copy)]
struct Run {
    /// Frames a block.
    block: usize,
    /// An LFO on the shifter's track sweeping one of its unused controls,
    /// so the chain is run in the LFO's short steps.
    lfo: bool,
    /// The plan sent a block after the mode, not with it.
    apart: bool,
    /// A panic this many blocks after the change.
    panic_after: Option<usize>,
}

impl Run {
    const PLAIN: Self = Self { block: BLOCK, lfo: false, apart: false, panic_after: None };

    /// The frame the change comes at: the first block start a second in.
    const fn switch(self) -> usize {
        (RATE as usize).div_ceil(self.block) * self.block
    }
}

/// Track 0 plays `through` into a pitch shifter at no shift in `from`,
/// track 1 plays `beside`; the mode turns to `to` a second in, with its
/// plan, as the panel sends it. The master's left side, mono.
fn render(through: Source, beside: Source, from: Mode, to: Mode) -> Vec<f32> {
    render_run(through, beside, (from, to), Run::PLAIN)
}

fn render_run(through: Source, beside: Source, (from, to): (Mode, Mode), run: Run) -> Vec<f32> {
    let mut engine = Engine::offline(RATE, run.block, 120.0, 1);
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
    if run.lfo {
        use phosphor_core::modulation::{Lfo, LfoSpec, Target, Taper};
        let mut lfo = Lfo::new(Target::Effect { slot: 0, param: PARAM_DETUNE }, 1);
        (lfo.sync, lfo.hz, lfo.depth) = (false, 3.0, 100);
        let spec = LfoSpec { lfo, base: 25.0, taper: Taper::Linear { min: 0.0, max: 50.0 } };
        engine.send(MixerCommand::SetLfo { track_id: 0, slot: 0, spec: Some(spec) });
    }
    engine.apply_pending();
    let before = run.switch() / run.block;
    let mut out = Vec::with_capacity(2 * before * run.block);
    for block in 0..2 * before {
        let value = mode_value(to);
        match (block.checked_sub(before), run.apart) {
            (Some(0), false) => engine.send(MixerCommand::SetFxParamRetimed { target, slot: 0, param: PARAM_MODE, value, plan: delays(to) }),
            (Some(0), true) => engine.send(MixerCommand::SetFxParam { target, slot: 0, param: PARAM_MODE, value }),
            (Some(1), true) => engine.send(MixerCommand::SetCompensation(plan(to))),
            _ => {}
        }
        if block.checked_sub(before).is_some() && block.checked_sub(before) == run.panic_after {
            engine.panic();
        }
        out.extend(engine.block(run.block, &[]).chunks(2).map(|frame| frame[0]));
    }
    out
}

/// RMS over each 5 ms of `y[from..to]`: the loudest and the quietest.
fn windows(y: &[f32], from: usize, to: usize) -> (f64, f64) {
    // Whole windows only: a few frames left over at the end read whatever
    // they happen to hold.
    y[from..to].as_chunks::<240>().0.iter().fold((0.0, f64::INFINITY), |(most, least), w| {
        let rms = (w.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / w.len() as f64).sqrt();
        (most.max(rms), least.min(rms))
    })
}

/// Where the change comes in the plain run: a second in, every mode long
/// settled.
const SWITCH: usize = Run::PLAIN.switch();

/// **The mix moves as one**: the same noise on two tracks, one through the
/// shifter at no shift and turned upside down, the other held back for it.
/// They cancel — and go on cancelling through the change of mode and after
/// it, because the shifter and the line holding the other track back cross
/// to the new delay on the same frame over the same 20 ms. Had either moved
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
        let apart = render_run(Source::Noise(-1.0), Source::Noise(1.0), (from, to), Run { apart: true, ..Run::PLAIN });
        let (parted, _) = windows(&apart, SWITCH - 4_800, apart.len());
        println!("{from:?} to {to:?}, the plan a block late: {:.1} dB left", db(parted));
        assert!(parted >= 4.0 * left, "{from:?} to {to:?}: a plan a block late left only {parted:.4}");
    }
}

/// **In step however the blocks fall**: the same cancelling tracks, the
/// change into clean and back, in blocks that do not divide clean's
/// priming (256, 1 000), with an LFO on the shifter's track running its
/// chain in short steps, and with a panic while clean primes or while the
/// modes cross. The wait is counted frame by frame on both sides and the
/// crossing starts on the frame it runs out, so what is left stays at the
/// filters' floor.
#[test]
fn the_mix_stays_in_step_in_any_blocks_with_an_lfo_or_a_panic() {
    let (level, _) = windows(&render(Source::Noise(0.0), Source::Noise(1.0), Mode::Tape, Mode::Tape), SWITCH / 2, SWITCH);
    let runs = [
        ("blocks of 256", Run { block: 256, ..Run::PLAIN }),
        ("blocks of 1000", Run { block: 1_000, ..Run::PLAIN }),
        ("an LFO, blocks of 128", Run { lfo: true, ..Run::PLAIN }),
        ("an LFO, blocks of 1000", Run { block: 1_000, lfo: true, ..Run::PLAIN }),
        ("a panic while clean primes", Run { panic_after: Some(10), ..Run::PLAIN }),
        ("a panic while the modes cross", Run { panic_after: Some(39), ..Run::PLAIN }),
    ];
    let db = |v: f64| 20.0 * (v / level).log10();
    for (name, run) in runs {
        for (from, to) in [(Mode::Tape, Mode::Clean), (Mode::Clean, Mode::Tape)] {
            let y = render_run(Source::Noise(-1.0), Source::Noise(1.0), (from, to), run);
            // A panic cuts both tracks' pasts to silence, and the sound
            // coming back steps in through the shifter's filters but not
            // through the plain line: a few milliseconds of edge, no more,
            // after which the two cancel as before — had the panic parted
            // them, the whole noise would be left from then on.
            let settled = run.panic_after.map_or(run.switch() - 4_800, |n| {
                run.switch() + (n + 1) * run.block + most_latency(f64::from(RATE)) + 960
            });
            let (edge, _) = windows(&y, run.switch() - 4_800, y.len());
            let (left, _) = windows(&y, settled, y.len());
            println!("{name}, {from:?} to {to:?}: at most {:.1} dB left, {:.1} dB at the most", db(left), db(edge));
            assert!(left <= 0.05 * level, "{name}, {from:?} to {to:?}: {left:.4} left of {level:.4}");
            assert!(edge <= 0.1 * level, "{name}, {from:?} to {to:?}: {edge:.4} at the edge of {level:.4}");
        }
    }
}

/// **No gap, no click on the other tracks**: a tone on a track held back
/// for a shifter, the shifter's own track silent. Through every change of
/// mode the tone never steps further from one sample to the next than it
/// does steadily (give or take a tenth), and never drops below nine
/// tenths of what a crossfade of the tone with itself the two delays
/// apart must — `|cos(π·f·Δ)|` of its level halfway across, where the
/// two are out of step, as any crossfade of one sound with itself dips —
/// and comes straight back. (This held a fixed 40% of a 440 Hz tone once,
/// which the law puts at 29% across tape to the harmonizer since tape's
/// reach was widened for an 808's sub; [`TONE_HZ`] keeps the law's floor
/// near the whole level on every change, so a real gap shows.)
#[test]
fn the_tracks_held_back_move_without_a_gap_or_a_click() {
    let fs = f64::from(RATE);
    for (from, to) in [(Mode::Tape, Mode::Clean), (Mode::Clean, Mode::Tape), (Mode::Tape, Mode::Harmonizer), (Mode::Harmonizer, Mode::Clean)] {
        let apart = mode_latency(from, fs).abs_diff(mode_latency(to, fs)) as f64;
        let floor = 0.9 * (std::f64::consts::PI * TONE_HZ * apart / fs).cos().abs();
        assert!(floor >= 0.5, "{from:?} to {to:?}: the tone is too near opposite phase across the change to show a gap ({floor:.2})");
        let y = render(Source::Noise(0.0), Source::Tone(TONE_HZ), from, to);
        let step = |a: usize, b: usize| y[a..b].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        // Into clean the crossing comes once clean has primed.
        let over = SWITCH + wait(to) + BLOCK + 2 * 960;
        let (steady, crossing) = (step(SWITCH / 2, SWITCH), step(SWITCH - BLOCK, over));
        let (level, _) = windows(&y, SWITCH / 2, SWITCH);
        let (_, quietest) = windows(&y, SWITCH, over);
        println!("{from:?} to {to:?}: largest step {crossing:.4} against {steady:.4}, quietest {:.0}%", 100.0 * quietest / level);
        assert!(crossing <= 1.1 * steady, "{from:?} to {to:?}: a step of {crossing:.4} against the tone's {steady:.4}");
        assert!(quietest >= floor * level, "{from:?} to {to:?}: the tone fell to {quietest:.4} of {level:.4}, under {:.0}%", 100.0 * floor);
    }
}
