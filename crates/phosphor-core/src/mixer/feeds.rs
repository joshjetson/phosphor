//! What an instrument feeds the returns itself — a Dream layer's own sends
//! — held back to the frame its track's dry sound reaches the fader.
//!
//! The dry sound goes through the track's inserts and then its delay line
//! (see `compensation`); a feed leaves the instrument beside it, so it is
//! held back by both at once, a line a return slot. A line runs every
//! block, fed or not, so what it holds still comes out after the layer
//! stops; while the track is played live it takes its feed in and gives it
//! straight out, as the dry line does.

use phosphor_plugin::sends::SendFeeds;

use super::compensation::FeedLines;
use crate::fx::MAX_RETURNS;

/// Where a held-back feed is copied to be delayed: one stereo pair a
/// return slot, for every strip in turn. Sized with the mixer, off the
/// audio thread.
pub(super) struct FeedScratch {
    left: [Vec<f32>; MAX_RETURNS],
    right: [Vec<f32>; MAX_RETURNS],
}

impl FeedScratch {
    pub(super) fn new(max_frames: usize) -> Self {
        Self { left: std::array::from_fn(|_| vec![0.0; max_frames]), right: std::array::from_fn(|_| vec![0.0; max_frames]) }
    }
}

/// What a strip feeds each return this block, a return slot each: the
/// instrument's own feed where its track holds nothing back, else the feed
/// — or silence, where nothing is fed now — through the slot's line.
pub(super) fn held_back<'a>(
    raw: Option<&'a SendFeeds>,
    lines: &mut FeedLines,
    scratch: &'a mut FeedScratch,
    frames: usize,
    monitored: bool,
) -> [Option<(&'a [f32], &'a [f32])>; MAX_RETURNS] {
    let mut out: [Option<(&'a [f32], &'a [f32])>; MAX_RETURNS] = [None; MAX_RETURNS];
    let FeedScratch { left, right } = scratch;
    for (slot, ((line, l), r)) in lines.iter_mut().zip(left.iter_mut()).zip(right.iter_mut()).enumerate() {
        let feed = raw.and_then(|f| f.feed(slot));
        let Some(line) = line.as_mut() else {
            out[slot] = feed;
            continue;
        };
        let frames = frames.min(l.len());
        let (l, r) = (&mut l[..frames], &mut r[..frames]);
        match feed {
            Some((fl, fr)) => {
                l.copy_from_slice(&fl[..frames]);
                r.copy_from_slice(&fr[..frames]);
            }
            None => {
                l.fill(0.0);
                r.fill(0.0);
            }
        }
        if monitored {
            line.feed(l, r);
        } else {
            line.process(l, r);
        }
        out[slot] = Some((&*l, &*r));
    }
    out
}
