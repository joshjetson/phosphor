//! The check every resting instrument's own tests share: two copies played
//! alike, one run every block and one through the engine's resting door,
//! must put out the same samples to the bit.
//!
//! The app's `resting` test holds every instrument to this on its factory
//! sounds. This is for what no factory sound reaches — a sampler's child
//! and its audition, one LFO shape on one patch — written beside the
//! instrument it checks.

use phosphor_core::denormal::NoDenormals;
use phosphor_core::rest;
use phosphor_plugin::{MidiEvent, Plugin};

/// Blocks of changing lengths, so nothing can lean on where blocks fall.
const LENGTHS: [usize; 5] = [256, 64, 113, 512, 200];

/// The longest of them: what the copies are started with.
pub(crate) const MAX_BLOCK: usize = 512;

/// One step of a performance played on both copies.
pub(crate) enum Step<'a> {
    /// `frames` of playing, `events` in the first block.
    Play(usize, Vec<MidiEvent>),
    /// The same touch to both — a knob, an audition, a child handed over.
    Touch(&'a dyn Fn(&mut dyn Plugin)),
}

/// Play `steps` on both copies and hold their output to the same bits.
/// Answers how many frames the resting copy rested.
pub(crate) fn rests_alike(awake: &mut dyn Plugin, resting: &mut dyn Plugin, steps: &[Step<'_>]) -> usize {
    let _flush = NoDenormals::new();
    let (mut al, mut ar, mut bl, mut br) = ([0.0; MAX_BLOCK], [0.0; MAX_BLOCK], [0.0; MAX_BLOCK], [0.0; MAX_BLOCK]);
    let (mut frame, mut rested, mut length) = (0usize, 0usize, 0usize);
    for step in steps {
        let (frames, events) = match step {
            Step::Play(frames, events) => (*frames, events.as_slice()),
            Step::Touch(touch) => {
                touch(awake);
                touch(resting);
                continue;
            }
        };
        let reach = events.iter().map(|e| e.sample_offset as usize + 1).max().unwrap_or(0);
        let mut left = frames.max(reach);
        let mut first = true;
        while left > 0 {
            length = (length + 1) % LENGTHS.len();
            let mut n = LENGTHS[length].min(left);
            if first {
                n = n.max(reach).min(left);
            }
            let ev: &[MidiEvent] = if first { events } else { &[] };
            awake.process(&[], &mut [&mut al[..n], &mut ar[..n]], ev);
            if ev.is_empty() && resting.at_rest() {
                rested += n;
            }
            rest::play_instrument(resting, &mut [&mut bl[..n], &mut br[..n]], ev, None);
            for (side, (a, b)) in [(&al, &bl), (&ar, &br)].into_iter().enumerate() {
                for i in 0..n {
                    assert!(
                        a[i].to_bits() == b[i].to_bits(),
                        "resting changed the sound at frame {} (side {side}): {:e} against {:e}",
                        frame + i,
                        a[i],
                        b[i]
                    );
                }
            }
            frame += n;
            left -= n;
            first = false;
        }
    }
    rested
}

/// A note on or off at `offset`.
pub(crate) fn note(on: bool, note: u8, offset: u32) -> MidiEvent {
    MidiEvent { sample_offset: offset, status: if on { 0x90 } else { 0x80 }, data1: note, data2: 100 }
}

/// Frames in `seconds` at `sr`.
pub(crate) fn frames(seconds: f64, sr: f64) -> usize {
    (seconds * sr) as usize
}
