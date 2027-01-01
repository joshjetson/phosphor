//! Every instrument, on a few of its programs: a chord, the silence after
//! it, knobs turned in the silence, and a chord struck mid-block.

use phosphor_app::factory;
use phosphor_app::state::InstrumentType;
use phosphor_core::denormal::NoDenormals;
use phosphor_core::rest;
use phosphor_plugin::{MidiEvent, Plugin};

use super::{seconds, wait, Compare, Pair, MAX_BLOCK, RATE};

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
/// hundred decibels down — as do the Junos' output couplings, which are
/// left to fall that far by themselves so their chorus hiss ends where it
/// always did.
const RESTS_WITHIN: &[(InstrumentType, f64)] = &[
    (InstrumentType::B3, 0.5),
    (InstrumentType::DrumRack, 12.5),
    (InstrumentType::Sampler, 0.1),
    (InstrumentType::DX7, 1.0),
    (InstrumentType::Rhodes, 1.0),
    (InstrumentType::Cs80, 10.5),
    (InstrumentType::Wavetable, 3.5),
    (InstrumentType::Synth, 1.0),
    (InstrumentType::Juno60, 13.0),
    (InstrumentType::Juno106, 13.0),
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

