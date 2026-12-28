//! Bigger delay lines taking over from the strips' own, a slice a block:
//! when a chain edit has every line keep more past (`compensation`), the
//! past is copied over a little at a time rather than all at once.

use super::compensation::{Compensation, DelayLine};

/// Frames of past the lines that grow copy for every second of audio, so
/// a block's share is the same slice of its time at any rate and size.
/// Measured on an M1 Max, a take-over of 32 768 frames is 43 µs: this is
/// 16 384 frames a 128-frame block at 48 kHz, under 1% of the block —
/// rather than every strip's at once, which for a big song was more than a
/// whole block — and always many times a block, so it always finishes.
const GROWTH_PER_SECOND: f64 = 6_144_000.0;

/// A plan whose bigger lines are still taking over from the strips', and
/// the one part way through: which strip, the first frame of its past
/// being copied, and how far the copy has got.
pub(super) struct Growth {
    plan: Box<Compensation>,
    copying: Option<(Strip, u64, u64)>,
}

/// A strip a plan names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Strip {
    Track(usize),
    Direct,
    Bus(usize),
}

impl Growth {
    pub(super) fn new(plan: Box<Compensation>) -> Self {
        Self { plan, copying: None }
    }

    /// The plan, to go home.
    pub(super) fn into_plan(self) -> Box<Compensation> {
        self.plan
    }
}

/// At the top of a block of `frames`, while the mixer keeps a plan whose
/// lines are bigger than the strips': copy the next slice of the strips'
/// past into them, oldest first — the copy outruns what is written, so it
/// catches up — and as each catches up, swap it in. Once none is left the
/// plan goes home holding the old lines.
pub(super) fn grow(mixer: &mut super::Mixer, frames: usize) {
    let Some(mut growth) = mixer.growing.take() else { return };
    let mut budget = (frames as f64 * GROWTH_PER_SECOND / f64::from(mixer.sample_rate.max(1))) as u64;
    let Growth { plan, copying } = &mut growth;
    let mut adopt = |strip: Strip, slot: &mut Option<DelayLine>, new: &mut Option<DelayLine>| -> bool {
        let (Some(old), Some(line)) = (slot.as_mut(), new.as_mut()) else { return false };
        if line.room() <= old.room() {
            return false;
        }
        if copying.is_none_or(|(at, ..)| at != strip) {
            // A copy starts only with a block's worth to spare: its oldest
            // frames are overwritten a block on, so the first slice has to
            // be past them by then.
            if budget < frames as u64 {
                return true;
            }
            let from = old.written().saturating_sub((old.room() + 1) as u64);
            *copying = Some((strip, from, from));
        }
        let Some((_, from, cursor)) = copying.as_mut() else { return true };
        let to = old.written().min(*cursor + budget);
        line.copy_past(old, *cursor, to);
        budget -= to - *cursor;
        *cursor = to;
        if to < old.written() {
            return true;
        }
        line.finish_take_over(old, *from);
        std::mem::swap(slot, new);
        *copying = None;
        false
    };
    let mut left = false;
    for (id, line) in &mut plan.tracks {
        if let Some(track) = mixer.tracks.iter_mut().find(|t| t.id == *id) {
            left |= adopt(Strip::Track(*id), &mut track.pdc, line);
        }
    }
    left |= adopt(Strip::Direct, &mut mixer.direct_pdc, &mut plan.direct);
    for (index, (bus, line)) in mixer.returns.iter_mut().zip(&mut plan.buses).enumerate() {
        left |= adopt(Strip::Bus(index), &mut bus.pdc, line);
    }
    if left {
        mixer.growing = Some(growth);
    } else {
        mixer.retire(super::Retired::Compensation(growth.into_plan()));
    }
}
