//! No instrument puts a steady offset on its output.
//!
//! An offset is not heard, but it is not free either: it eats headroom in
//! every stage after the instrument, it thumps when a note starts and stops,
//! and a compressor or a saturator downstream treats it as signal. A real
//! synthesizer's output is coupled through a capacitor, which is why none of
//! them has one. Before the instruments had one, 770 held notes across the
//! banks measured over the limit here: the DX7's PERC BRASS 11% of its
//! level, the Juno-106's organs nearly 3%, the Prophet-6 on 251 notes.
//!
//! So every factory patch of every instrument is held on a low key and a
//! middle one, and the offset over the held part is measured against the
//! level of the note as it is heard.
//!
//! # A steady offset, not a slow movement
//!
//! A window of a second and a half cannot tell an offset from something
//! that moves more slowly than the window: a slow LFO on a pulse's width,
//! the difference tone of two FM operators a hertz apart, a long attack
//! lifting a filter's bias. Those are part of the sound, the hardware's own
//! coupling passes them as well, and they average away as the note is held
//! longer, where an offset stays put however long it is held. So a note
//! that shows one in the short window is held for twenty-four seconds and
//! judged on what stayed put through both halves of that — which costs a
//! few hundred long renders rather than three thousand.

use phosphor_plugin::{MidiEvent, Plugin};

#[allow(dead_code)]
mod banks;

const SAMPLE_RATE: f64 = 44_100.0;
const BLOCK: usize = 256;
/// 1.5 s: a whole note at 160 bpm.
const SHORT: usize = 258;
/// 24 s: each half of the held part holds the slowest LFO in the banks,
/// the Prophet-6's 0.09 Hz, through about a cycle.
const LONG: usize = 4134;
/// The most offset allowed, as a share of the note's RMS — well under 1%.
const LIMIT: f64 = 0.005;
/// A note quieter than this is a patch that does not speak on that key —
/// −60 dBFS, where its offset against its own near-silence means nothing.
const QUIET: f64 = 1.0e-3;

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / x.len() as f64).sqrt()
}

/// The mean of `x` under a Hann window, so that the part cycles at either
/// end do not pass for an offset.
fn mean(x: &[f32]) -> f64 {
    let n = x.len();
    let (mut weighed, mut weights) = (0.0f64, 0.0f64);
    for (i, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos();
        weighed += f64::from(v) * w;
        weights += w;
    }
    weighed / weights
}

/// The left channel of `note` struck and held for `blocks` blocks.
fn held(plugin: &mut dyn Plugin, note: u8, blocks: usize) -> Vec<f32> {
    plugin.init(SAMPLE_RATE, BLOCK);
    plugin.reset();
    let on = [MidiEvent { sample_offset: 0, status: 0x90, data1: note, data2: 100 }];
    let mut left = vec![0.0f32; BLOCK];
    let mut right = vec![0.0f32; BLOCK];
    let mut kept = Vec::with_capacity(blocks * BLOCK);
    for block in 0..blocks {
        left.fill(0.0);
        right.fill(0.0);
        let mut outs: [&mut [f32]; 2] = [&mut left, &mut right];
        plugin.process(&[], &mut outs, if block == 0 { &on } else { &[] });
        kept.extend_from_slice(&left);
    }
    kept
}

/// The offset `note` carries on `make`'s instrument, as a share of the
/// note's level, when it is over the limit and stays there however long
/// the note is held.
fn steady_offset(make: &dyn Fn() -> Box<dyn Plugin>, note: u8) -> Option<f64> {
    let short = held(make().as_mut(), note, SHORT);
    let level = rms(&short);
    if level < QUIET || mean(&short[short.len() / 2..]).abs() / level <= LIMIT {
        return None;
    }
    // An offset is in both halves of the long hold, the same way up; what
    // moves is not. The smaller half is what stayed put.
    let long = held(make().as_mut(), note, LONG);
    let (early, late) = long[short.len()..].split_at((long.len() - short.len()) / 2);
    let (early, late) = (mean(early), mean(late));
    let steady = if early.signum() == late.signum() { early.abs().min(late.abs()) } else { 0.0 };
    // Against the louder of the note's first second and a half and its
    // whole hold: a pad that takes seconds to swell is as loud as it gets
    // well after the first, and a pluck long before the last.
    Some(steady / level.max(rms(&long))).filter(|&share| share > LIMIT)
}

#[test]
fn no_factory_patch_carries_an_offset() {
    let patches = banks::every_patch();
    let offenders: Vec<String> = banks::measure_each(&patches, |patch| {
        [36, 60]
            .into_iter()
            .filter_map(|note| {
                let share = steady_offset(&patch.make, note)?;
                Some(format!("{} {} note {note}: {:.2}%", patch.instrument, patch.name, share * 100.0))
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(offenders.is_empty(), "{} notes carry an offset:\n{}", offenders.len(), offenders.join("\n"));
}