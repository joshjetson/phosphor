//! Every instrument and every effect rests without changing a sample.
//!
//! Each is made twice. One is run every block, as the mix ran everything
//! before resting existed; the other is run the way the mix runs it now,
//! through `phosphor_core::rest`, which lets it rest whenever it says it is
//! at rest. Both are played the same: a chord or a burst, a long silence,
//! a knob turned in the silence, then another chord or burst struck in the
//! middle of a block. Every sample of the two must be the same, and the
//! ones that are meant to rest must have rested.
//!
//! Blocks of changing lengths, so nothing can lean on where blocks fall.

use phosphor_app::factory;
use phosphor_app::state::{FxType, InstrumentType};
use phosphor_core::denormal::NoDenormals;
use phosphor_core::fx::{Effect, FxContext};
use phosphor_core::rest;
use phosphor_plugin::{MidiEvent, Plugin};

const RATE: f64 = 48_000.0;
const MAX_BLOCK: usize = 512;
const LENGTHS: [usize; 5] = [256, 64, 113, 512, 200];

fn seconds(s: f64) -> usize {
    (s * RATE) as usize
}

/// The two copies' samples, held side by side.
#[derive(Default)]
struct Compare {
    frame: usize,
    rested: usize,
    first_rest: Option<usize>,
}

impl Compare {
    /// The silence being waited through starts here: its rests are counted
    /// afresh. Answers the frame it starts at.
    fn start_silence(&mut self) -> usize {
        self.rested = 0;
        self.first_rest = None;
        self.frame
    }

    fn block(&mut self, what: &str, a: [&[f32]; 2], b: [&[f32]; 2], rested: bool) {
        for side in 0..2 {
            for (i, (x, y)) in a[side].iter().zip(b[side]).enumerate() {
                assert!(
                    x.to_bits() == y.to_bits(),
                    "{what}: resting changed the sound at frame {} (side {side}): {x:e} against {y:e}",
                    self.frame + i
                );
            }
        }
        if rested {
            self.rested += a[0].len();
            self.first_rest.get_or_insert(self.frame);
        }
        self.frame += a[0].len();
    }
}

struct Pair<T: ?Sized> {
    awake: Box<T>,
    resting: Box<T>,
    length: usize,
}

impl<T: ?Sized> Pair<T> {
    fn next_len(&mut self, left: usize) -> usize {
        self.length = (self.length + 1) % LENGTHS.len();
        LENGTHS[self.length].min(left)
    }
}

fn chord(offset: u32, on: bool) -> Vec<MidiEvent> {
    [48u8, 55, 60, 64, 67]
        .iter()
        .map(|&n| MidiEvent { sample_offset: offset, status: if on { 0x90 } else { 0x80 }, data1: n, data2: 100 })
        .collect()
}

/// Play `frames` of the pair, `events` at the top of the first block.
fn play(pair: &mut Pair<dyn Plugin + Send>, cmp: &mut Compare, what: &str, frames: usize, events: &[MidiEvent]) {
    let (mut al, mut ar, mut bl, mut br) = (vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]);
    let reach = events.iter().map(|e| e.sample_offset as usize + 1).max().unwrap_or(0);
    let mut left = frames.max(reach);
    let mut first = true;
    while left > 0 {
        let mut n = pair.next_len(left);
        if first {
            n = n.max(reach).min(left);
        }
        let ev: &[MidiEvent] = if first { events } else { &[] };
        pair.awake.process(&[], &mut [&mut al[..n], &mut ar[..n]], ev);
        let rested = ev.is_empty() && pair.resting.at_rest();
        rest::play_instrument(pair.resting.as_mut(), &mut [&mut bl[..n], &mut br[..n]], ev, None);
        cmp.block(what, [&al[..n], &ar[..n]], [&bl[..n], &br[..n]], rested);
        left -= n;
        first = false;
    }
}

/// How long a silence is waited through: a second past when the thing is
/// meant to have rested, or two seconds for one that never rests — still
/// held to every sample.
fn wait(within: Option<f64>) -> usize {
    seconds(within.map_or(2.0, |w| w + 1.0))
}

/// One instrument on one program: how long after its chord it first
/// rested, or `None` if it never did.
fn instrument(kind: InstrumentType, params: &[f32], what: &str, within: Option<f64>) -> Option<f64> {
    let _flush = NoDenormals::new();
    let mut pair: Pair<dyn Plugin + Send> = Pair {
        awake: factory::load(kind, params, RATE, MAX_BLOCK),
        resting: factory::load(kind, params, RATE, MAX_BLOCK),
        length: 0,
    };
    let mut cmp = Compare::default();
    play(&mut pair, &mut cmp, what, seconds(0.2), &[]);
    play(&mut pair, &mut cmp, what, seconds(0.3), &chord(37, true));
    let released = cmp.start_silence();
    play(&mut pair, &mut cmp, what, 1, &chord(0, false));
    // The silence: until it has rested a while, or past when it should.
    let cap = released + wait(within);
    while cmp.frame < cap && cmp.rested < seconds(0.5) {
        play(&mut pair, &mut cmp, what, seconds(0.25), &[]);
    }
    let first = cmp.first_rest.map(|f| (f - released) as f64 / RATE);
    // A knob turned while it rests, both copies alike: whatever it moves
    // must wake the one that rests, or keep it resting only if nothing
    // would have sounded or changed.
    let count = pair.awake.parameter_count();
    if count > 0 {
        for index in [count / 3, count / 2, count - 1] {
            let value = 1.0 - pair.awake.get_parameter(index);
            pair.awake.set_parameter(index, value);
            pair.resting.set_parameter(index, value);
            play(&mut pair, &mut cmp, what, seconds(0.2), &[]);
        }
    }
    play(&mut pair, &mut cmp, what, seconds(0.5), &chord(91, true));
    play(&mut pair, &mut cmp, what, seconds(0.3), &chord(5, false));
    first
}

/// Instruments that must come to rest after their chord, and how soon: the
/// slowest of the programs played here, and a margin. The long ones are
/// sounding all that while: a drum rack kit with a drum that rings on to
/// the rack's twelve-second cap on a voice, a CS-80 patch with its SUSTAIN
/// lever at the top, ten seconds of release, and the TEO-5's and the
/// Prophet-6's delays, whose tails rest only at exact zero, some six
/// hundred decibels down.
const RESTS_WITHIN: &[(InstrumentType, f64)] = &[
    (InstrumentType::B3, 0.5),
    (InstrumentType::DrumRack, 12.5),
    (InstrumentType::Sampler, 0.1),
    (InstrumentType::DX7, 1.0),
    (InstrumentType::Rhodes, 1.0),
    (InstrumentType::Cs80, 10.5),
    (InstrumentType::Wavetable, 3.5),
    (InstrumentType::Synth, 1.0),
    (InstrumentType::Juno60, 4.0),
    (InstrumentType::Juno106, 5.0),
    (InstrumentType::LittlePhatty, 3.0),
    (InstrumentType::Prophet6, 5.0),
    (InstrumentType::Odyssey, 1.0),
    (InstrumentType::Jupiter8, 2.0),
    (InstrumentType::Teo5, 7.0),
];

#[test]
fn every_instrument_rests_without_changing_a_sample() {
    let kinds: Vec<InstrumentType> = InstrumentType::ALL.iter().copied().filter(|k| !k.is_sequencer()).collect();
    std::thread::scope(|scope| {
        for kind in kinds {
            scope.spawn(move || {
                let sounds = factory::sounds(kind);
                let picks: Vec<usize> = match sounds.len() {
                    0 => vec![],
                    n => {
                        let mut p = vec![0, n / 2, n - 1];
                        p.dedup();
                        p
                    }
                };
                let programs: Vec<Vec<f32>> =
                    if picks.is_empty() { vec![Vec::new()] } else { picks.iter().map(|&i| sounds[i].params.clone()).collect() };
                let within = RESTS_WITHIN.iter().find(|(k, _)| *k == kind).map(|&(_, w)| w);
                for (n, params) in programs.iter().enumerate() {
                    let what = format!("{} program {n}", kind.label());
                    let rested = instrument(kind, params, &what, within);
                    if let Some(within) = within {
                        let at = rested.unwrap_or_else(|| panic!("{what} never rested"));
                        assert!(at <= within, "{what} rested only {at:.2} s after its chord, not within {within} s");
                    }
                }
            });
        }
    });
}

// ── Effects ──

fn context(tempo: f32) -> FxContext<'static> {
    FxContext { tempo_bpm: tempo, ..FxContext::bare(RATE as f32) }
}

fn burst(at: usize, n: usize, left: &mut [f32], right: &mut [f32]) {
    for i in 0..n {
        let t = (at + i) as f32;
        left[i] = (t * 0.031).sin() * 0.5 + (t * 0.0071).sin() * 0.3;
        right[i] = (t * 0.027).sin() * 0.4;
    }
}

/// Run `frames` of the pair; a burst in, or silence.
fn feed(pair: &mut Pair<dyn Effect>, cmp: &mut Compare, what: &str, frames: usize, loud: bool, tempo: f32) {
    let (mut al, mut ar, mut bl, mut br) = (vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK], vec![0.0; MAX_BLOCK]);
    let ctx = context(tempo);
    let mut left = frames;
    while left > 0 {
        let n = pair.next_len(left);
        if loud {
            burst(cmp.frame, n, &mut al, &mut ar);
        } else {
            al[..n].fill(0.0);
            ar[..n].fill(0.0);
        }
        bl[..n].copy_from_slice(&al[..n]);
        br[..n].copy_from_slice(&ar[..n]);
        pair.awake.process(&mut al[..n], &mut ar[..n], &ctx);
        let rested = !loud && pair.resting.at_rest(&ctx);
        rest::run_effect(pair.resting.as_mut(), &mut bl[..n], &mut br[..n], &ctx);
        cmp.block(what, [&al[..n], &ar[..n]], [&bl[..n], &br[..n]], rested);
        left -= n;
    }
}

fn build(fx: FxType, params: &[f32]) -> Box<dyn Effect> {
    let mut e = phosphor_app::fx::build(fx).expect("built in");
    e.init(RATE, MAX_BLOCK);
    for (i, &v) in params.iter().enumerate() {
        e.set_parameter(i, v);
    }
    e.reset();
    e
}

/// One effect at `params`: how long after its burst it first rested.
fn effect(fx: FxType, params: &[f32], what: &str, within: Option<f64>) -> Option<f64> {
    let _flush = NoDenormals::new();
    let mut pair: Pair<dyn Effect> = Pair { awake: build(fx, params), resting: build(fx, params), length: 0 };
    let mut cmp = Compare::default();
    feed(&mut pair, &mut cmp, what, seconds(0.2), false, 120.0);
    feed(&mut pair, &mut cmp, what, seconds(0.3), true, 120.0);
    let stopped = cmp.start_silence();
    let cap = stopped + wait(within);
    while cmp.frame < cap && cmp.rested < seconds(0.5) {
        feed(&mut pair, &mut cmp, what, seconds(0.25), false, 120.0);
    }
    let first = cmp.first_rest.map(|f| (f - stopped) as f64 / RATE);
    // The tempo moves while it rests: whatever follows the tempo must
    // follow it the same resting or not.
    feed(&mut pair, &mut cmp, what, seconds(0.3), false, 97.0);
    let count = pair.awake.parameter_count();
    for index in [count / 3, count / 2, count.saturating_sub(1)] {
        let Some(info) = pair.awake.parameter_info(index) else { continue };
        let now = pair.awake.get_parameter(index);
        let value = if now > (info.min + info.max) / 2.0 { info.min } else { info.max };
        pair.awake.set_parameter(index, value);
        pair.resting.set_parameter(index, value);
        feed(&mut pair, &mut cmp, what, seconds(0.2), false, 97.0);
    }
    feed(&mut pair, &mut cmp, what, seconds(0.4), true, 97.0);
    feed(&mut pair, &mut cmp, what, seconds(0.6), false, 97.0);
    first
}

/// Effects that must come to rest once their tail has died, and how soon
/// at their default settings. A reverb or a delay rests only once its tail
/// is exact zero, some six hundred decibels down, so theirs are long.
const EFFECT_RESTS_WITHIN: &[(FxType, f64)] =
    &[(FxType::Reverb, 25.0), (FxType::Delay, 28.0), (FxType::TimeProcessor, 0.5)];

/// Settings past the defaults that rest differently: another algorithm or
/// mode, a clock of the song's, a modulator that turns. Each is set over
/// the defaults and played as they are, held to every sample, and to a
/// bound where it has one. `None` is a setting that may never rest — a
/// loop fed back to singing, a frozen one — and is held to every sample
/// all the same.
#[allow(clippy::type_complexity)]
const EFFECT_VARIANTS: &[(FxType, &str, &[(usize, f32)], Option<f64>)] = {
    use phosphor_dsp::fx::{delay as d, reverb as r, time_processor as t};
    &[
        (FxType::Reverb, "room", &[(r::PARAM_ALGORITHM, 1.0), (r::PARAM_DECAY_S, 0.4)], Some(7.0)),
        (FxType::Reverb, "hall", &[(r::PARAM_ALGORITHM, 2.0), (r::PARAM_DECAY_S, 0.4), (r::PARAM_MOD_DEPTH, 100.0)], Some(8.0)),
        (FxType::Reverb, "spring", &[(r::PARAM_ALGORITHM, 3.0), (r::PARAM_DECAY_S, 0.4)], Some(8.0)),
        (FxType::Reverb, "dry", &[(r::PARAM_MIX, 0.0), (r::PARAM_DECAY_S, 0.4)], Some(8.0)),
        (FxType::Delay, "bbd", &[(d::PARAM_MODE, 1.0)], Some(27.0)),
        (FxType::Delay, "tape, three heads", &[(d::PARAM_MODE, 2.0), (d::PARAM_HEADS, 6.0), (d::PARAM_SYNC, 0.0), (d::PARAM_TIME_MS, 60.0)], Some(17.0)),
        (FxType::Delay, "ping-pong, free, ducked", &[(d::PARAM_ROUTING, 1.0), (d::PARAM_SYNC, 0.0), (d::PARAM_TIME_MS, 90.0), (d::PARAM_DUCK, 60.0)], Some(12.0)),
        (FxType::Delay, "singing", &[(d::PARAM_FEEDBACK, 150.0)], None),
        (FxType::Delay, "frozen", &[(d::PARAM_FREEZE, 1.0)], None),
        (FxType::TimeProcessor, "synced sine", &[(t::PARAM_SYNC, 1.0), (t::PARAM_WAVE, 0.0)], Some(0.5)),
        (FxType::TimeProcessor, "series, exponential", &[(t::PARAM_ROUTE, 1.0), (t::PARAM_WAVE, 3.0)], Some(0.5)),
        (FxType::TimeProcessor, "singing", &[(t::PARAM_FEEDBACK, 105.0)], None),
    ]
};

/// Play `fx` at `params` and hold it to `within`, if it has a bound.
fn effect_rests(fx: FxType, params: &[f32], what: &str, within: Option<f64>) {
    let rested = effect(fx, params, what, within);
    if let Some(within) = within {
        let at = rested.unwrap_or_else(|| panic!("{what} never rested"));
        assert!(at <= within, "{what} rested only {at:.2} s after its input stopped, not within {within} s");
    }
}

#[test]
fn every_effect_rests_without_changing_a_sample() {
    std::thread::scope(|scope| {
        for &fx in FxType::ALL {
            scope.spawn(move || {
                let defaults = phosphor_app::fx::default_params(fx);
                let within = EFFECT_RESTS_WITHIN.iter().find(|(k, _)| *k == fx).map(|&(_, w)| w);
                effect_rests(fx, &defaults, &format!("{fx:?}"), within);
                for &(_, name, set, within) in EFFECT_VARIANTS.iter().filter(|v| v.0 == fx) {
                    let mut params = defaults.clone();
                    for &(index, value) in set {
                        params[index] = value;
                    }
                    effect_rests(fx, &params, &format!("{fx:?} {name}"), within);
                }
            });
        }
    });
}
