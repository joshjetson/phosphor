//! The signal either side of one insert, for the panel the player is
//! looking at: what goes into the effect and what comes out, copied into
//! two rings the screen reads.
//!
//! One tap in the whole mixer, on the one slot whose panel is open, and
//! none while no panel is — a strip's insert, a playground circle's or a
//! Dream layer's ([`TapAt`]). It sits in its chain while that chain runs
//! (see [`FxChain`]): a strip's for good, a circle's or a layer's lent to
//! it for the block by what holds the tap between blocks, since those
//! chains are rebuilt on every change. So it is written by whichever
//! thread runs that chain — a strip's job on any core, but only ever one
//! at a time — and it reads the slot's buffers without touching them, so
//! what is heard is the same samples with it or without.
//!
//! The audio thread's whole share is two copies a block of the frames it
//! already has, into rings built off it. A full ring drops what it cannot
//! take rather than waiting (see [`RecordTap::push`]): the screen reads the
//! newest and lets the rest go.
//!
//! A slot that is resting writes silence, as it puts out silence: the
//! screen shows what flows, and the tap keeps nothing awake.

use super::{FxChain, FxTarget};
use crate::record_tap::{short_tap, RecordTap, TakeReader, TapKeep};

/// Which chain a tap listens in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapAt {
    /// A track's, a return's or the master's inserts.
    Strip(FxTarget),
    /// A playground circle's effects, by its id, on the player playing it.
    Circle(u16),
    /// A Dream layer's effects: layer `part` of the patch sounding on the
    /// track `track`.
    Layer { track: usize, part: usize },
}

/// The audio thread's end: the slot it listens at, and its two rings.
/// Boxed, so lending it to a chain and taking it back is a pointer's move.
pub struct FxTap {
    slot: usize,
    pre: RecordTap,
    post: RecordTap,
}

/// The screen's end: what went into the slot and what came out, as
/// interleaved stereo frames.
pub struct FxTapReader {
    pub pre: TakeReader,
    pub post: TakeReader,
}

/// A tap at insert `slot` whose rings hold `frames` frames each, the
/// screen's end, and what the screen keeps of both rings while the mixer
/// holds them — so the audio thread's drop of its end is never the free of
/// one. Built off the audio thread, box and all.
#[must_use]
pub fn fx_tap(slot: usize, frames: usize) -> (Box<FxTap>, FxTapReader, [TapKeep; 2]) {
    let (pre, pre_reader, pre_keep) = short_tap(frames);
    let (post, post_reader, post_keep) = short_tap(frames);
    (Box::new(FxTap { slot, pre, post }), FxTapReader { pre: pre_reader, post: post_reader }, [pre_keep, post_keep])
}

impl FxTap {
    /// The insert it listens at.
    #[must_use]
    pub const fn slot(&self) -> usize {
        self.slot
    }

    /// What is about to go into the slot.
    #[inline]
    pub(crate) fn before(&mut self, left: &[f32], right: &[f32]) {
        push(&mut self.pre, left, right);
    }

    /// What the slot put out.
    #[inline]
    pub(crate) fn after(&mut self, left: &[f32], right: &[f32]) {
        push(&mut self.post, left, right);
    }
}

fn push(ring: &mut RecordTap, left: &[f32], right: &[f32]) {
    for (&l, &r) in left.iter().zip(right) {
        ring.push(l, r);
    }
}

impl FxChain {
    /// Put a tap in the chain, handing back the one it replaces for the
    /// caller to send away — on the audio thread, down the retire channel.
    pub fn set_tap(&mut self, tap: Option<Box<FxTap>>) -> Option<Box<FxTap>> {
        std::mem::replace(&mut self.tap, tap)
    }

    /// Run `body` with `tap` lent to this chain — a circle's or a layer's,
    /// which holds no tap of its own — and take it back after: two pointer
    /// moves, whatever the chain.
    pub fn lend_tap<R>(&mut self, tap: &mut Option<Box<FxTap>>, body: impl FnOnce(&mut Self) -> R) -> R {
        let own = self.set_tap(tap.take());
        let answer = body(self);
        *tap = self.set_tap(own);
        answer
    }

    /// The tap, if this chain has it.
    #[must_use]
    pub fn tap(&self) -> Option<&FxTap> {
        self.tap.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{Effect, FxContext, FxParamInfo, FxScratch};

    /// Halves whatever it is handed.
    struct Half;

    impl Effect for Half {
        fn name(&self) -> &'static str {
            "half"
        }
        fn init(&mut self, _: f64, _: usize) {}
        fn process(&mut self, left: &mut [f32], right: &mut [f32], _: &FxContext<'_>) {
            left.iter_mut().chain(right.iter_mut()).for_each(|s| *s *= 0.5);
        }
        fn reset(&mut self) {}
        fn parameter_count(&self) -> usize {
            0
        }
        fn parameter_info(&self, _: usize) -> Option<FxParamInfo> {
            None
        }
        fn get_parameter(&self, _: usize) -> f32 {
            0.0
        }
        fn set_parameter(&mut self, _: usize, _: f32) {}
    }

    fn chain_of(slots: usize) -> FxChain {
        let mut chain = FxChain::new(48_000);
        for at in 0..slots {
            assert!(chain.insert(at, Box::new(Half)).is_none());
        }
        chain
    }

    fn run(chain: &mut FxChain, value: f32) -> Vec<f32> {
        let (mut l, mut r) = (vec![value; 64], vec![value; 64]);
        chain.process(&mut l, &mut r, &FxContext::bare(48_000.0), &mut FxScratch::new(64));
        l
    }

    fn drain(reader: &mut TakeReader) -> Vec<f32> {
        let mut out = vec![0.0; 256];
        let got = reader.read(&mut out);
        out.truncate(got * 2);
        out
    }

    /// The tap hears its own slot's input and output, and no other's: in
    /// the middle of three halvers, 1.0 goes in as 0.5 and comes out 0.25.
    #[test]
    fn the_tap_hears_its_own_slot_either_side() {
        let mut chain = chain_of(3);
        let (tap, mut reader, _keep) = fx_tap(1, 4096);
        assert!(chain.set_tap(Some(tap)).is_none());
        run(&mut chain, 1.0);
        let (pre, post) = (drain(&mut reader.pre), drain(&mut reader.post));
        assert_eq!(pre.len(), 128, "64 stereo frames in");
        assert!(pre.iter().all(|&s| s == 0.5), "pre {:?}", &pre[..4]);
        assert!(post.iter().all(|&s| s == 0.25), "post {:?}", &post[..4]);
    }

    /// What the chain puts out is the same samples tapped or not.
    #[test]
    fn a_tapped_chain_sounds_the_same() {
        let plain = run(&mut chain_of(2), 0.7);
        let mut tapped = chain_of(2);
        tapped.set_tap(Some(fx_tap(0, 4096).0));
        assert_eq!(run(&mut tapped, 0.7), plain);
    }

    /// A bypassed slot's two sides are the same signal; a tap past the end
    /// of the chain hears nothing.
    #[test]
    fn a_bypassed_slot_reads_the_same_either_side_and_a_missing_one_nothing() {
        let mut chain = chain_of(1);
        chain.set_bypass(0, true);
        chain.reset();
        let (tap, mut reader, _keep) = fx_tap(0, 4096);
        chain.set_tap(Some(tap));
        run(&mut chain, 0.3);
        assert_eq!(drain(&mut reader.pre), drain(&mut reader.post));
        let (tap, mut reader, _keep) = fx_tap(4, 4096);
        chain.set_tap(Some(tap));
        run(&mut chain, 0.3);
        assert!(drain(&mut reader.pre).is_empty() && drain(&mut reader.post).is_empty());
    }
}
