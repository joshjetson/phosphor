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

/// The song playing at `tempo`, at `frame`: what a synced LFO is seated on.
fn context(tempo: f32, frame: usize) -> FxContext<'static> {
    let seconds = frame as f64 / RATE;
    let bpm = f64::from(tempo);
    let transport = phosphor_plugin::TransportInfo { playing: true, tempo_bpm: bpm, seconds, beats: seconds * bpm / 60.0, ..Default::default() };
    FxContext { tempo_bpm: tempo, playing: true, transport, ..FxContext::bare(RATE as f32) }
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
    let mut left = frames;
    while left > 0 {
        let n = pair.next_len(left);
        let ctx = context(tempo, cmp.frame);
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
        let frame = cmp.frame;
        cmp.block(what, [&al[..n], &ar[..n]], [&bl[..n], &br[..n]], rested);
        let (a, b) = (meter_reading(pair.awake.as_ref()), meter_reading(pair.resting.as_ref()));
        assert!(a == b, "{what}: resting changed what the meter shows after frame {frame}: {a:?} against {b:?}");
        left -= n;
    }
}

/// Everything an effect's meter shows the panel, as bits: a resting effect
/// must show what a running one would.
fn meter_reading(effect: &dyn Effect) -> Option<[u32; 4]> {
    effect.gr_meter().map(|m| {
        let (current, peak) = m.get();
        let bits = |v: Option<f32>| v.map_or(u32::MAX, f32::to_bits);
        [current.to_bits(), peak.to_bits(), bits(m.input_db()), bits(m.position())]
    })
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

/// One effect as `make` builds it, held to every sample resting or not,
/// and — when `within` is given — to resting that soon after its burst.
fn effect(make: &dyn Fn() -> Box<dyn Effect>, what: &str, within: Option<f64>) {
    let _flush = NoDenormals::new();
    let mut pair: Pair<dyn Effect> = Pair { awake: make(), resting: make(), length: 0 };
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
    for index in [count / 5, count / 3, count / 2, count.saturating_sub(1)] {
        let Some(info) = pair.awake.parameter_info(index) else { continue };
        let now = pair.awake.get_parameter(index);
        let value = if now > (info.min + info.max) / 2.0 { info.min } else { info.max };
        pair.awake.set_parameter(index, value);
        pair.resting.set_parameter(index, value);
        feed(&mut pair, &mut cmp, what, seconds(0.2), false, 97.0);
    }
    feed(&mut pair, &mut cmp, what, seconds(0.4), true, 97.0);
    feed(&mut pair, &mut cmp, what, seconds(0.6), false, 97.0);
    if let Some(within) = within {
        let at = first.unwrap_or_else(|| panic!("{what} never rested"));
        assert!(at <= within, "{what} rested only {at:.3} s after its input stopped, not within {within} s");
    }
}

/// Effects that must come to rest once their tail has died, and how soon
/// at their default settings. A reverb or a delay rests only once its tail
/// is exact zero, some six hundred decibels down, so theirs are long.
const EFFECT_RESTS_WITHIN: &[(FxType, f64)] = &[
    (FxType::Reverb, 25.0),
    (FxType::Delay, 28.0),
    (FxType::TimeProcessor, 0.5),
    (FxType::Compressor, 4.0),
    (FxType::Eq, 0.1),
    (FxType::Filter, 0.1),
    (FxType::Gate, 0.3),
    (FxType::Saturator, 3.0),
    (FxType::Tape, 1.5),
    (FxType::Utility, 0.1),
    (FxType::VintageSampler, 2.0),
];

/// An effect, a name for its settings, how soon it must rest at them if it
/// must, and the controls that differ from its defaults.
type Variant = (FxType, &'static str, Option<f64>, &'static [(usize, f32)]);

/// Settings past the defaults that change whether or how an effect rests —
/// an LFO on, a synced one, a resonance ringing, a noise that never stops —
/// each held to every sample like the defaults, and to a time where one is
/// given. `None` is a setting that may never rest — a loop fed back to
/// singing, a frozen one, a hiss — and is held to every sample all the same.
const EFFECT_VARIANTS: &[Variant] = {
    use phosphor_dsp::fx::{compressor as c, eq as e, filter as f, gate as g, saturator as s, tape as t, utility as u, vintage_sampler as v};
    use phosphor_dsp::fx::{delay as d, reverb as r, time_processor as tp};
    const fn band(band: usize, field: usize) -> usize {
        band * e::PARAMS_PER_BAND + field
    }
    &[
        (FxType::Reverb, "room", Some(7.0), &[(r::PARAM_ALGORITHM, 1.0), (r::PARAM_DECAY_S, 0.4)]),
        (FxType::Reverb, "hall", Some(8.0), &[(r::PARAM_ALGORITHM, 2.0), (r::PARAM_DECAY_S, 0.4), (r::PARAM_MOD_DEPTH, 100.0)]),
        (FxType::Reverb, "spring", Some(8.0), &[(r::PARAM_ALGORITHM, 3.0), (r::PARAM_DECAY_S, 0.4)]),
        (FxType::Reverb, "dry", Some(8.0), &[(r::PARAM_MIX, 0.0), (r::PARAM_DECAY_S, 0.4)]),
        (FxType::Delay, "bbd", Some(27.0), &[(d::PARAM_MODE, 1.0)]),
        (FxType::Delay, "tape, three heads", Some(17.0), &[(d::PARAM_MODE, 2.0), (d::PARAM_HEADS, 6.0), (d::PARAM_SYNC, 0.0), (d::PARAM_TIME_MS, 60.0)]),
        (FxType::Delay, "ping-pong, free, ducked", Some(12.0), &[(d::PARAM_ROUTING, 1.0), (d::PARAM_SYNC, 0.0), (d::PARAM_TIME_MS, 90.0), (d::PARAM_DUCK, 60.0)]),
        (FxType::Delay, "singing", None, &[(d::PARAM_FEEDBACK, 150.0)]),
        (FxType::Delay, "frozen", None, &[(d::PARAM_FREEZE, 1.0)]),
        (FxType::TimeProcessor, "synced sine", Some(0.5), &[(tp::PARAM_SYNC, 1.0), (tp::PARAM_WAVE, 0.0)]),
        (FxType::TimeProcessor, "series, exponential", Some(0.5), &[(tp::PARAM_ROUTE, 1.0), (tp::PARAM_WAVE, 3.0)]),
        (FxType::TimeProcessor, "singing", None, &[(tp::PARAM_FEEDBACK, 105.0)]),
        (FxType::Compressor, "rms, keyed high-pass, half mix", Some(1.5), &[(c::PARAM_THRESHOLD_DB, -40.0), (c::PARAM_RELEASE_MS, 40.0), (c::PARAM_MIX, 50.0), (c::PARAM_SENSE, 1.0), (c::PARAM_SC_HPF_HZ, 150.0)]),
        // The slow release network takes minutes to let go of its last
        // hundredth of a decibel, so this one is held to the sound alone.
        (FxType::Compressor, "auto release", None, &[(c::PARAM_THRESHOLD_DB, -40.0), (c::PARAM_AUTO_RELEASE, 1.0)]),
        (FxType::Eq, "bands turned", Some(1.5), &[(band(0, 4), 24.0), (band(0, 5), 1.0), (band(1, 2), 9.0), (band(3, 2), -6.0), (band(3, 3), 6.0)]),
        (FxType::Saturator, "biased, crushed, half mix", Some(3.0), &[(s::PARAM_BIAS, 60.0), (s::PARAM_MODE, 3.0), (s::PARAM_BITS, 6.0), (s::PARAM_RATE, 4_000.0), (s::PARAM_MIX, 50.0)]),
        (FxType::Gate, "ducking, looking ahead, keyed filter", Some(0.3), &[(g::PARAM_RANGE, -20.0), (g::PARAM_FLIP, 1.0), (g::PARAM_LOOKAHEAD, 2.0), (g::PARAM_HIGH_PASS, 200.0), (g::PARAM_LOW_PASS, 4_000.0)]),
        (FxType::Tape, "hiss", None, &[(t::PARAM_HISS, 40.0)]),
        (FxType::Utility, "filters in, panned", Some(2.0), &[(u::PARAM_GAIN, -6.0), (u::PARAM_PAN, 30.0), (u::PARAM_WIDTH, 150.0), (u::PARAM_BASS_MONO, 1.0), (u::PARAM_DC, 1.0)]),
        (FxType::Utility, "inverted", None, &[(u::PARAM_INVERT_LEFT, 1.0), (u::PARAM_CHANNELS, 2.0)]),
        (FxType::VintageSampler, "hiss off, narrow, half mix", Some(1.5), &[(v::PARAM_HISS_DBFS, v::HISS_OFF_DBFS), (v::PARAM_BANDWIDTH_HZ, 4_000.0), (v::PARAM_FILTER, 30.0), (v::PARAM_MIX, 50.0)]),
        (FxType::VintageSampler, "loud hiss, mono", Some(2.0), &[(v::PARAM_HISS_DBFS, -50.0), (v::PARAM_MONO, 1.0), (v::PARAM_BRILLIANCE, 40.0), (v::PARAM_INPUT_DB, 12.0)]),
        (FxType::Tape, "still transport, half mix", Some(1.5), &[(t::PARAM_WOW, 0.0), (t::PARAM_FLUTTER, 0.0), (t::PARAM_MIX, 50.0)]),
        (FxType::Tape, "driven hard", Some(1.5), &[(t::PARAM_DRIVE, 100.0), (t::PARAM_SPEED, 0.0), (t::PARAM_AZIMUTH_DEG, 1.0)]),
        (FxType::Filter, "lfo and follower", Some(0.1), &[(f::PARAM_LFO_AMOUNT, 2.0), (f::PARAM_ENV_AMOUNT, 3.0), (f::PARAM_MIX, 60.0)]),
        (FxType::Filter, "synced lfo", Some(0.1), &[(f::PARAM_LFO_AMOUNT, 1.5), (f::PARAM_SYNC, 1.0), (f::PARAM_PHASE, 90.0)]),
        (FxType::Filter, "ringing ladder", None, &[(f::PARAM_TYPE, 2.0), (f::PARAM_CUTOFF, 800.0), (f::PARAM_RESONANCE, 100.0)]),
        (FxType::Filter, "ringing band-pass", None, &[(f::PARAM_TYPE, 6.0), (f::PARAM_CUTOFF, 300.0), (f::PARAM_RESONANCE, 97.0), (f::PARAM_DRIVE, 12.0)]),
    ]
};

#[test]
fn every_effect_rests_without_changing_a_sample() {
    std::thread::scope(|scope| {
        for &fx in FxType::ALL {
            scope.spawn(move || {
                let defaults = phosphor_app::fx::default_params(fx);
                let within = EFFECT_RESTS_WITHIN.iter().find(|(k, _)| *k == fx).map(|&(_, w)| w);
                let what = format!("{fx:?}");
                effect(&|| build(fx, &defaults), &what, within);
                for &(_, name, within, set) in EFFECT_VARIANTS.iter().filter(|(k, ..)| *k == fx) {
                    let mut params = defaults.clone();
                    for &(index, value) in set {
                        params[index] = value;
                    }
                    effect(&|| build(fx, &params), &format!("{what} {name}"), within);
                }
            });
        }
    });
}

/// The strip's own EQ, which is on every track and is not an insert: flat
/// it is asleep, and turned it must rest like any other.
#[test]
fn the_channel_eq_rests_without_changing_a_sample() {
    use phosphor_app::fx::channel_eq::ChannelEqFx;
    use phosphor_dsp::fx::channel_eq::EqSettings;
    let turned = [
        ("flat", EqSettings::FLAT),
        ("turned", EqSettings { low_cut: true, low_db: 6.0, mid_db: -9.0, mid_hz: 400.0, high_db: 4.5, ..EqSettings::FLAT }),
    ];
    for (name, settings) in turned {
        let make = || -> Box<dyn Effect> {
            let mut eq = ChannelEqFx::new(settings);
            eq.init(RATE, MAX_BLOCK);
            Box::new(eq)
        };
        effect(&make, &format!("channel eq {name}"), Some(0.5));
    }
}
